//! Runtime icon generation shared by `vcode` and `vcode-setup`.
//!
//! Keeping the icon in code means the executables carry no external assets.

use eframe::egui;

/// Build a simple 64x64 icon (a blue "V" on a dark rounded square).
pub fn make_icon() -> egui::IconData {
    const SIZE: u32 = 64;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];

    let background = [0x1E_u8, 0x1E, 0x1E];
    let accent = [0x00_u8, 0x7A, 0xCC];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;

            // Rounded square mask.
            let cx = (px - 32.0).abs();
            let cy = (py - 32.0).abs();
            let radius = 14.0;
            let qx = (cx - (32.0 - radius)).max(0.0);
            let qy = (cy - (32.0 - radius)).max(0.0);
            if qx * qx + qy * qy > radius * radius {
                continue;
            }

            let distance = distance_to_segment(px, py, 18.0, 20.0, 32.0, 46.0)
                .min(distance_to_segment(px, py, 32.0, 46.0, 46.0, 20.0));

            let color = if distance < 4.5 {
                let t = ((4.5 - distance) / 1.5).clamp(0.0, 1.0);
                [
                    lerp(background[0], accent[0], t),
                    lerp(background[1], accent[1], t),
                    lerp(background[2], accent[2], t),
                    255,
                ]
            } else {
                [background[0], background[1], background[2], 255]
            };

            let index = ((y * SIZE + x) * 4) as usize;
            rgba[index..index + 4].copy_from_slice(&color);
        }
    }

    egui::IconData {
        rgba,
        width: SIZE,
        height: SIZE,
    }
}

fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round() as u8
}

fn distance_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let length_sq = vx * vx + vy * vy;
    let t = if length_sq > 0.0 {
        ((wx * vx + wy * vy) / length_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = px - (ax + t * vx);
    let dy = py - (ay + t * vy);
    (dx * dx + dy * dy).sqrt()
}
