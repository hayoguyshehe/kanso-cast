struct LayerUniforms {
    rect: vec4<f32>,      // x, y, w, h (normalized 0..1)
    crop: vec4<f32>,      // left, top, right, bottom (normalized 0..1)
    params: vec4<f32>,    // opacity, corner_radius_px, quad_w_px, quad_h_px
    chroma: vec4<f32>,    // key_r, key_g, key_b, chroma_enabled
    color_adj: vec4<f32>, // similarity, smoothness, brightness, contrast
    extra: vec4<f32>,     // saturation, flip_h, flip_v, rotation_rad
    enhance_a: vec4<f32>, // enabled, exposure, temperature, tint
    enhance_b: vec4<f32>, // skin_smooth, sharpen, lut_preset, bg_blur_strength
    enhance_c: vec4<f32>, // bg_blur_mode, texel_w, texel_h, 0.0
    privacy_rect: vec4<f32>,   // x, y, w, h (normalized 0..1)
    privacy_params: vec4<f32>, // enabled, strength, pixelate, 0.0
}

@group(0) @binding(0)
var<uniform> u: LayerUniforms;

@group(0) @binding(1)
var layer_tex: texture_2d<f32>;

@group(0) @binding(2)
var layer_samp: sampler;

struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) local_uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VertexOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
    );
    let corner = corners[vid];

    var px = u.rect.x + corner.x * u.rect.z;
    var py = u.rect.y + corner.y * u.rect.w;
    let rot = u.extra.w;
    if abs(rot) > 0.0001 {
        let cx = u.rect.x + u.rect.z * 0.5;
        let cy = u.rect.y + u.rect.w * 0.5;
        let dx = px - cx;
        let dy = py - cy;
        let c = cos(rot);
        let s = sin(rot);
        px = cx + dx * c - dy * s;
        py = cy + dx * s + dy * c;
    }
    let ndc = vec2<f32>(px * 2.0 - 1.0, 1.0 - py * 2.0);

    let u_min = clamp(u.crop.x, 0.0, 0.98);
    let v_min = clamp(u.crop.y, 0.0, 0.98);
    let u_max = clamp(1.0 - u.crop.z, u_min + 0.01, 1.0);
    let v_max = clamp(1.0 - u.crop.w, v_min + 0.01, 1.0);
    let uv_cx = select(corner.x, 1.0 - corner.x, u.extra.y > 0.5);
    let uv_cy = select(corner.y, 1.0 - corner.y, u.extra.z > 0.5);

    var out: VertexOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = vec2<f32>(mix(u_min, u_max, uv_cx), mix(v_min, v_max, uv_cy));
    out.local_uv = corner;
    return out;
}

fn rgb_to_cbcr(c: vec3<f32>) -> vec2<f32> {
    let cb = -0.168736 * c.r - 0.331264 * c.g + 0.5 * c.b;
    let cr = 0.5 * c.r - 0.418688 * c.g - 0.081312 * c.b;
    return vec2<f32>(cb, cr);
}

fn rounded_box_sdf(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let q = abs(p) - half_size + vec2<f32>(radius, radius);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    var col = textureSample(layer_tex, layer_samp, in.uv);

    // Optional GPU Regional Privacy Blur / Mosaic (`LayerFilter.privacy_blur`): zero cost when off.
    if u.privacy_params.x > 0.5 {
        let px = in.local_uv.x;
        let py = in.local_uv.y;
        let rx = clamp(u.privacy_rect.x, 0.0, 1.0);
        let ry = clamp(u.privacy_rect.y, 0.0, 1.0);
        let rw = max(u.privacy_rect.z, 0.001);
        let rh = max(u.privacy_rect.w, 0.001);
        if px >= rx && px <= (rx + rw) && py >= ry && py <= (ry + rh) {
            let str_amt = clamp(u.privacy_params.y, 0.05, 1.0);
            let texel = max(u.enhance_c.yz, vec2<f32>(0.001, 0.001));
            if u.privacy_params.z > 0.5 {
                let cells = mix(64.0, 10.0, str_amt);
                let snapped = (floor(in.uv * cells) + vec2<f32>(0.5, 0.5)) / cells;
                col = textureSampleLevel(
                    layer_tex,
                    layer_samp,
                    clamp(snapped, vec2<f32>(0.001), vec2<f32>(0.999)),
                    0.0
                );
            } else {
                let step_uv = texel * mix(2.0, 14.0, str_amt);
                var acc = col.rgb;
                acc += textureSampleLevel(layer_tex, layer_samp, in.uv + vec2<f32>(step_uv.x, 0.0), 0.0).rgb;
                acc += textureSampleLevel(layer_tex, layer_samp, in.uv + vec2<f32>(-step_uv.x, 0.0), 0.0).rgb;
                acc += textureSampleLevel(layer_tex, layer_samp, in.uv + vec2<f32>(0.0, step_uv.y), 0.0).rgb;
                acc += textureSampleLevel(layer_tex, layer_samp, in.uv + vec2<f32>(0.0, -step_uv.y), 0.0).rgb;
                acc += textureSampleLevel(layer_tex, layer_samp, in.uv + vec2<f32>(step_uv.x, step_uv.y), 0.0).rgb;
                acc += textureSampleLevel(layer_tex, layer_samp, in.uv + vec2<f32>(-step_uv.x, step_uv.y), 0.0).rgb;
                acc += textureSampleLevel(layer_tex, layer_samp, in.uv + vec2<f32>(step_uv.x, -step_uv.y), 0.0).rgb;
                acc += textureSampleLevel(layer_tex, layer_samp, in.uv + vec2<f32>(-step_uv.x, -step_uv.y), 0.0).rgb;
                col = vec4<f32>(acc / 9.0, col.a);
            }
        }
    }

    // Optional GPU Webcam Enhance shader (`mod.webcam-enhance`): zero cost when disabled.
    if u.enhance_a.x > 0.5 {
        let texel = max(u.enhance_c.yz, vec2<f32>(0.0005, 0.0005));
        let uv_c = in.uv;
        let s_u = textureSample(layer_tex, layer_samp, uv_c + vec2<f32>(0.0, -texel.y * 1.5)).rgb;
        let s_d = textureSample(layer_tex, layer_samp, uv_c + vec2<f32>(0.0, texel.y * 1.5)).rgb;
        let s_l = textureSample(layer_tex, layer_samp, uv_c + vec2<f32>(-texel.x * 1.5, 0.0)).rgb;
        let s_r = textureSample(layer_tex, layer_samp, uv_c + vec2<f32>(texel.x * 1.5, 0.0)).rgb;

        // 1. Edge-preserving 5-tap bilateral skin smoothing
        let smooth_amt = clamp(u.enhance_b.x, 0.0, 1.0);
        if smooth_amt > 0.01 {
            let w_u = exp(-dot(s_u - col.rgb, s_u - col.rgb) * 28.0);
            let w_d = exp(-dot(s_d - col.rgb, s_d - col.rgb) * 28.0);
            let w_l = exp(-dot(s_l - col.rgb, s_l - col.rgb) * 28.0);
            let w_r = exp(-dot(s_r - col.rgb, s_r - col.rgb) * 28.0);
            let w_sum = 1.0 + w_u + w_d + w_l + w_r;
            let blur5 = (col.rgb + s_u * w_u + s_d * w_d + s_l * w_l + s_r * w_r) / w_sum;
            col = vec4<f32>(mix(col.rgb, blur5, smooth_amt * 0.85), col.a);
        }

        // 2. Crisp detail unsharp mask sharpen
        let sharp_amt = clamp(u.enhance_b.y, 0.0, 1.0);
        if sharp_amt > 0.01 {
            let avg_n = (s_u + s_d + s_l + s_r) * 0.25;
            col = vec4<f32>(clamp(col.rgb + (col.rgb - avg_n) * (sharp_amt * 1.15), vec3<f32>(0.0), vec3<f32>(1.0)), col.a);
        }

        // 3. Portrait edge bokeh background blur (`bg_blur_strength > 0`)
        let blur_str = clamp(u.enhance_b.w, 0.0, 1.0);
        if blur_str > 0.01 {
            let dist_c = length((in.local_uv - vec2<f32>(0.5, 0.45)) * vec2<f32>(1.15, 0.9));
            let mask = smoothstep(0.32, 0.62, dist_c);
            let wide_offset = texel * 5.0;
            let b0 = textureSample(layer_tex, layer_samp, uv_c + vec2<f32>(wide_offset.x, wide_offset.y)).rgb;
            let b1 = textureSample(layer_tex, layer_samp, uv_c + vec2<f32>(-wide_offset.x, wide_offset.y)).rgb;
            let b2 = textureSample(layer_tex, layer_samp, uv_c + vec2<f32>(wide_offset.x, -wide_offset.y)).rgb;
            let b3 = textureSample(layer_tex, layer_samp, uv_c + vec2<f32>(-wide_offset.x, -wide_offset.y)).rgb;
            let bg_avg = (s_u + s_d + s_l + s_r + b0 + b1 + b2 + b3) * 0.125;
            col = vec4<f32>(mix(col.rgb, bg_avg, mask * blur_str), col.a);
        }

        // 4. Exposure & White Balance (Temperature / Tint)
        let ev_scale = pow(2.0, clamp(u.enhance_a.y, -2.0, 2.0));
        var e_rgb = col.rgb * ev_scale;
        let temp = clamp(u.enhance_a.z, -1.0, 1.0);
        let tint = clamp(u.enhance_a.w, -1.0, 1.0);
        e_rgb.r += temp * 0.12;
        e_rgb.b -= temp * 0.12;
        e_rgb.g -= tint * 0.09;

        // 5. LUT Color Presets (1=Cinematic Teal/Orange, 2=Warm Studio, 3=Cyberpunk, 4=Clean Neutral)
        let lut = u.enhance_b.z;
        if lut > 0.5 && lut < 1.5 {
            e_rgb = vec3<f32>(e_rgb.r * 1.06 + 0.02, e_rgb.g * 1.01, e_rgb.b * 0.94 + 0.04);
        } else if lut >= 1.5 && lut < 2.5 {
            e_rgb = vec3<f32>(e_rgb.r * 1.08 + 0.02, e_rgb.g * 1.02, e_rgb.b * 0.88);
        } else if lut >= 2.5 && lut < 3.5 {
            e_rgb = vec3<f32>(e_rgb.r * 1.05 + 0.03, e_rgb.g * 0.94, e_rgb.b * 1.12 + 0.05);
        } else if lut >= 3.5 {
            let l_n = dot(e_rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
            e_rgb = mix(vec3<f32>(l_n), e_rgb, 1.12);
        }
        col = vec4<f32>(clamp(e_rgb, vec3<f32>(0.0), vec3<f32>(1.0)), col.a);
    }

    // Rounded corners alpha mask in pixel coordinates
    let quad_size = max(vec2<f32>(u.params.z, u.params.w), vec2<f32>(2.0, 2.0));
    let half_size = quad_size * 0.5;
    let radius = clamp(u.params.y, 0.0, min(half_size.x, half_size.y));
    if radius > 0.5 {
        let p = (in.local_uv - vec2<f32>(0.5, 0.5)) * quad_size;
        let dist = rounded_box_sdf(p, half_size, radius);
        let aa = 1.0 - smoothstep(-1.0, 1.0, dist);
        col.a *= aa;
    }

    // YCbCr Chroma Key cutout + spill suppression
    if u.chroma.w > 0.5 {
        let key_rgb = u.chroma.xyz;
        let dist = distance(rgb_to_cbcr(col.rgb), rgb_to_cbcr(key_rgb));
        let sim = max(u.color_adj.x, 0.01);
        let smooth_w = max(u.color_adj.y, 0.01);
        let key_mask = smoothstep(sim, sim + smooth_w, dist);
        col.a *= key_mask;

        // Gentle green-spill suppression on semi-transparent edges
        if key_rgb.g > key_rgb.r && key_rgb.g > key_rgb.b {
            let max_rb = max(col.r, col.b);
            if col.g > max_rb {
                let spill = (col.g - max_rb) * (1.0 - key_mask * 0.65);
                col.g -= spill * 0.7;
            }
        }
    }

    // Brightness, contrast, and saturation grading
    var rgb = col.rgb;
    let brightness = u.color_adj.z;
    let contrast = max(u.color_adj.w, 0.0);
    let saturation = max(u.extra.x, 0.0);

    rgb = (rgb - vec3<f32>(0.5)) * contrast + vec3<f32>(0.5) + vec3<f32>(brightness);
    let luma = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    rgb = mix(vec3<f32>(luma), rgb, saturation);
    rgb = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));

    let out_alpha = clamp(col.a * u.params.x, 0.0, 1.0);
    return vec4<f32>(rgb, out_alpha);
}
