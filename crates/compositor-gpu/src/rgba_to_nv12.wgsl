@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> nv12_words: array<u32>;
@group(0) @binding(2) var<uniform> dims: vec4<u32>; // x=width, y=height, z=y_word_count, w=0

fn rgb_to_y(rgb: vec3<f32>) -> u32 {
    let luma = 16.0 + 219.0 * (0.2126 * rgb.r + 0.7152 * rgb.g + 0.0722 * rgb.b);
    return u32(clamp(round(luma), 16.0, 235.0));
}

fn sample_2x2_avg(x0: i32, y0: i32, max_x: i32, max_y: i32) -> vec3<f32> {
    let c00 = textureLoad(src_tex, vec2<i32>(min(x0, max_x), min(y0, max_y)), 0).rgb;
    let c10 = textureLoad(src_tex, vec2<i32>(min(x0 + 1, max_x), min(y0, max_y)), 0).rgb;
    let c01 = textureLoad(src_tex, vec2<i32>(min(x0, max_x), min(y0 + 1, max_y)), 0).rgb;
    let c11 = textureLoad(src_tex, vec2<i32>(min(x0 + 1, max_x), min(y0 + 1, max_y)), 0).rgb;
    return (c00 + c10 + c01 + c11) * 0.25;
}

fn rgb_to_u(rgb: vec3<f32>) -> u32 {
    let u = 128.0 + 224.0 * (-0.1146 * rgb.r - 0.3854 * rgb.g + 0.5000 * rgb.b);
    return u32(clamp(round(u), 16.0, 240.0));
}

fn rgb_to_v(rgb: vec3<f32>) -> u32 {
    let v = 128.0 + 224.0 * (0.5000 * rgb.r - 0.4542 * rgb.g - 0.0458 * rgb.b);
    return u32(clamp(round(v), 16.0, 240.0));
}

@compute @workgroup_size(8, 8, 1)
fn cs_luma(@builtin(global_invocation_id) gid: vec3<u32>) {
    let words_per_row = dims.x / 4u;
    if gid.x >= words_per_row || gid.y >= dims.y {
        return;
    }

    let x_base = i32(gid.x * 4u);
    let y = i32(gid.y);
    let y0 = rgb_to_y(textureLoad(src_tex, vec2<i32>(x_base + 0, y), 0).rgb);
    let y1 = rgb_to_y(textureLoad(src_tex, vec2<i32>(x_base + 1, y), 0).rgb);
    let y2 = rgb_to_y(textureLoad(src_tex, vec2<i32>(x_base + 2, y), 0).rgb);
    let y3 = rgb_to_y(textureLoad(src_tex, vec2<i32>(x_base + 3, y), 0).rgb);

    let packed = y0 | (y1 << 8u) | (y2 << 16u) | (y3 << 24u);
    nv12_words[gid.y * words_per_row + gid.x] = packed;
}

@compute @workgroup_size(8, 8, 1)
fn cs_chroma(@builtin(global_invocation_id) gid: vec3<u32>) {
    let words_per_row = dims.x / 4u;
    let uv_rows = dims.y / 2u;
    if gid.x >= words_per_row || gid.y >= uv_rows {
        return;
    }

    let max_x = i32(dims.x) - 1;
    let max_y = i32(dims.y) - 1;
    let x0 = i32(gid.x * 4u);
    let y0 = i32(gid.y * 2u);

    let avg0 = sample_2x2_avg(x0, y0, max_x, max_y);
    let avg1 = sample_2x2_avg(x0 + 2, y0, max_x, max_y);

    let u0 = rgb_to_u(avg0);
    let v0 = rgb_to_v(avg0);
    let u1 = rgb_to_u(avg1);
    let v1 = rgb_to_v(avg1);

    let packed = u0 | (v0 << 8u) | (u1 << 16u) | (v1 << 24u);
    nv12_words[dims.z + gid.y * words_per_row + gid.x] = packed;
}
