use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
#[cfg(windows)]
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::Result;
#[cfg(windows)]
use core_types::hide_console_window;
#[cfg(windows)]
use encoder_output::find_ffmpeg;
use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder};
use parking_lot::Mutex;

use crate::registry::qr_matrix;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualCamStats {
    pub port: u16,
    pub lan_url: String,
    pub mjpeg_url: String,
    pub connected_clients: usize,
    pub frames_served: u64,
    pub directshow_devices: Vec<String>,
}

/// Probes optional third-party DirectShow virtual webcam drivers installed on Windows (if any).
#[cfg(windows)]
pub fn probe_directshow_virtual_cams() -> Vec<String> {
    let Some(ffmpeg) = find_ffmpeg() else {
        return Vec::new();
    };
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-list_devices", "true", "-f", "dshow", "-i", "dummy"]);
    hide_console_window(&mut cmd);
    let Ok(out) = cmd.output() else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&out.stderr);
    let mut cams = Vec::new();
    for line in text.lines() {
        if !line.contains("(video)") {
            continue;
        }
        if let Some(q1) = line.find('"') {
            if let Some(q2) = line[q1 + 1..].find('"') {
                let name = &line[q1 + 1..q1 + 1 + q2];
                let lower = name.to_ascii_lowercase();
                if lower.contains("virtual")
                    || lower.contains("obs")
                    || lower.contains("unity")
                    || lower.contains("kanso")
                {
                    cams.push(name.to_string());
                }
            }
        }
    }
    cams
}

#[cfg(not(windows))]
pub fn probe_directshow_virtual_cams() -> Vec<String> {
    Vec::new()
}

/// Zero-bloat MJPEG Virtual Camera HTTP server bound strictly to loopback (`http://127.0.0.1:PORT/video.mjpeg`).
/// Consumes 0 JPEG CPU while `connected_clients == 0`.
pub struct VirtualCamService {
    port: u16,
    latest_jpeg: Arc<Mutex<(u64, Arc<Vec<u8>>)>>,
    last_push: Mutex<Instant>,
    connected_clients: Arc<AtomicUsize>,
    frames_served: Arc<AtomicU64>,
    dshow_devices: Vec<String>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl VirtualCamService {
    pub fn start(port: u16) -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let actual_port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let latest_jpeg = Arc::new(Mutex::new((0u64, Arc::new(Vec::new()))));
        let connected_clients = Arc::new(AtomicUsize::new(0));
        let frames_served = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let dshow_devices = probe_directshow_virtual_cams();

        let jpg_ref = latest_jpeg.clone();
        let cli_ref = connected_clients.clone();
        let srv_ref = frames_served.clone();
        let stop_ref = stop.clone();

        let handle = thread::Builder::new()
            .name("kanso-virtual-cam".to_string())
            .spawn(move || {
                while !stop_ref.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _addr)) => {
                            let j = jpg_ref.clone();
                            let c = cli_ref.clone();
                            let f = srv_ref.clone();
                            let s = stop_ref.clone();
                            let _ = thread::Builder::new()
                                .name("kanso-vcam-client".to_string())
                                .spawn(move || handle_client(stream, j, c, f, s));
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(25));
                        }
                        Err(_) => break,
                    }
                }
            })?;

        Ok(Self {
            port: actual_port,
            latest_jpeg,
            last_push: Mutex::new(Instant::now() - Duration::from_secs(1)),
            connected_clients,
            frames_served,
            dshow_devices,
            stop,
            handle: Some(handle),
        })
    }

    pub fn lan_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn mjpeg_url(&self) -> String {
        format!("http://127.0.0.1:{}/video.mjpeg", self.port)
    }

    pub fn local_mjpeg_url(&self) -> String {
        format!("http://127.0.0.1:{}/video.mjpeg", self.port)
    }

    pub fn qr_matrix(&self) -> Result<(usize, Vec<bool>)> {
        qr_matrix(&self.lan_url())
    }

    pub fn stats(&self) -> VirtualCamStats {
        VirtualCamStats {
            port: self.port,
            lan_url: self.lan_url(),
            mjpeg_url: self.mjpeg_url(),
            connected_clients: self.connected_clients.load(Ordering::Relaxed),
            frames_served: self.frames_served.load(Ordering::Relaxed),
            directshow_devices: self.dshow_devices.clone(),
        }
    }

    /// Encodes a downscaled JPEG ONLY when >=1 HTTP MJPEG viewer is actively connected.
    pub fn push_rgba_frame(&self, rgba: &[u8], w: u32, h: u32) {
        if self.connected_clients.load(Ordering::Relaxed) == 0 || w == 0 || h == 0 {
            return;
        }
        {
            let mut lp = self.last_push.lock();
            if lp.elapsed() < Duration::from_millis(32) {
                return;
            }
            *lp = Instant::now();
        }
        let expected = (w as usize) * (h as usize) * 4;
        if rgba.len() < expected {
            return;
        }
        let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
        for px in rgba[..expected].chunks_exact(4) {
            rgb.push(px[0]);
            rgb.push(px[1]);
            rgb.push(px[2]);
        }
        let mut jpeg_buf = Vec::with_capacity(64 * 1024);
        let enc = JpegEncoder::new_with_quality(&mut jpeg_buf, 78);
        if enc
            .write_image(&rgb, w, h, ExtendedColorType::Rgb8)
            .is_ok()
        {
            let mut guard = self.latest_jpeg.lock();
            guard.0 = guard.0.wrapping_add(1);
            guard.1 = Arc::new(jpeg_buf);
        }
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for VirtualCamService {
    fn drop(&mut self) {
        self.stop();
    }
}

fn handle_client(
    mut stream: TcpStream,
    latest_jpeg: Arc<Mutex<(u64, Arc<Vec<u8>>)>>,
    clients: Arc<AtomicUsize>,
    frames_served: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let mut req = [0u8; 2048];
    let n = stream.read(&mut req).unwrap_or(0);
    if n == 0 {
        return;
    }
    let head = String::from_utf8_lossy(&req[..n]);
    let is_mjpeg = head.lines().next().unwrap_or("").contains("/video.mjpeg");

    if !is_mjpeg {
        let body = concat!(
            "<!doctype html><html><body style='margin:0;background:#0b0e14;display:grid;place-items:center;height:100vh'>",
            "<img src='/video.mjpeg' style='max-width:100%;max-height:100%;border-radius:10px' />",
            "</body></html>"
        );
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(resp.as_bytes());
        let _ = stream.flush();
        return;
    }

    clients.fetch_add(1, Ordering::Relaxed);
    struct DropDec(Arc<AtomicUsize>);
    impl Drop for DropDec {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::Relaxed);
        }
    }
    let _guard = DropDec(clients);

    let header = "HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=kansoframe\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n";
    if stream.write_all(header.as_bytes()).is_err() || stream.flush().is_err() {
        return;
    }

    let mut last_seq = 0u64;
    while !stop.load(Ordering::Relaxed) {
        let (seq, jpeg) = {
            let g = latest_jpeg.lock();
            (g.0, g.1.clone())
        };
        if seq != last_seq && !jpeg.is_empty() {
            last_seq = seq;
            let part_head = format!(
                "--kansoframe\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n",
                jpeg.len()
            );
            if stream.write_all(part_head.as_bytes()).is_err()
                || stream.write_all(&jpeg).is_err()
                || stream.write_all(b"\r\n").is_err()
                || stream.flush().is_err()
            {
                break;
            }
            frames_served.fetch_add(1, Ordering::Relaxed);
        } else {
            thread::sleep(Duration::from_millis(20));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_camera_streams_valid_mjpeg_multipart_when_client_connects() {
        let mut vcam = VirtualCamService::start(0).expect("start virtual cam server");
        let url_parts = vcam.local_mjpeg_url();
        assert!(vcam.mjpeg_url().starts_with("http://127.0.0.1:"));
        let addr = url_parts
            .strip_prefix("http://")
            .unwrap()
            .split('/')
            .next()
            .unwrap()
            .to_string();

        let mut client = TcpStream::connect(&addr).expect("connect vcam");
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        client
            .write_all(b"GET /video.mjpeg HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .unwrap();
        client.flush().unwrap();

        // Wait briefly for server handler to increment connected_clients
        for _ in 0..20 {
            if vcam.stats().connected_clients > 0 {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        assert!(vcam.stats().connected_clients >= 1);

        let rgba = vec![34u8, 211, 238, 255].repeat(64 * 36);
        vcam.push_rgba_frame(&rgba, 64, 36);

        let mut buf = vec![0u8; 4096];
        let mut collected = Vec::new();
        for _ in 0..20 {
            match client.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    collected.extend_from_slice(&buf[..n]);
                    if collected.windows(2).any(|w| w == [0xFF, 0xD8]) {
                        break;
                    }
                }
                Err(_) => thread::sleep(Duration::from_millis(20)),
            }
        }
        let text = String::from_utf8_lossy(&collected);
        assert!(text.contains("--kansoframe"));
        assert!(collected.windows(2).any(|w| w == [0xFF, 0xD8]));

        drop(client);
        vcam.stop();
    }
}
