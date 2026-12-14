use std::io::Write;
use std::net::TcpStream;

use uuid::Uuid;

pub fn new_pair_token(len: usize) -> String {
    let raw = Uuid::new_v4().simple().to_string();
    raw.chars().take(len.clamp(8, 32)).collect()
}

pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn extract_query_param(target: &str, param_name: &str) -> Option<String> {
    let query = target.split_once('?')?.1;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k.trim() == param_name {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

pub fn extract_request_token(http_head: &str, query_param: &str) -> Option<String> {
    let first_line = http_head.lines().next().unwrap_or("");
    let target = first_line.split_whitespace().nth(1).unwrap_or("");
    if let Some(qval) = extract_query_param(target, query_param) {
        if !qval.is_empty() {
            return Some(qval);
        }
    }
    for line in http_head.lines().skip(1) {
        if let Some((name, val)) = line.split_once(':') {
            let low = name.trim().to_ascii_lowercase();
            let v = val.trim();
            if low == "x-kanso-token" && !v.is_empty() {
                return Some(v.to_string());
            }
            if low == "authorization" {
                if let Some(bearer) = v
                    .strip_prefix("Bearer ")
                    .or_else(|| v.strip_prefix("bearer "))
                {
                    let b = bearer.trim();
                    if !b.is_empty() {
                        return Some(b.to_string());
                    }
                }
            }
        }
    }
    None
}

pub fn authorize_or_401(
    stream: &mut TcpStream,
    http_head: &str,
    query_param: &str,
    expected: &str,
) -> bool {
    if let Some(provided) = extract_request_token(http_head, query_param) {
        if constant_time_eq(&provided, expected) {
            return true;
        }
    }
    let body = r#"{"ok":false,"error":"Invalid or missing pairing token"}"#;
    let resp = format!(
        "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
    false
}
