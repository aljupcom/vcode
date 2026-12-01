//! Build script that generates a crisp Windows `.ico` logo for vcode and
//! embeds it into the Windows PE executable (`vcode.exe` and `vcode-setup.exe`)
//! via MinGW `windres` (if available) so Explorer, Taskbar, and Shortcuts show
//! the blue V app icon.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let ico_path = out_dir.join("vcode.ico");
    let rc_path = out_dir.join("vcode.rc");
    let res_path = out_dir.join("vcode_icon.o");

    let ico_bytes = build_bmp_ico(64);
    if fs::write(&ico_path, ico_bytes).is_err() {
        return;
    }
    let rc_content = format!(
        "1 ICON \"{}\"\n",
        ico_path.display().to_string().replace('\\', "/")
    );
    if fs::write(&rc_path, rc_content).is_err() {
        return;
    }

    let status = Command::new("windres")
        .args([
            rc_path.to_str().unwrap_or_default(),
            "-O",
            "coff",
            "-o",
            res_path.to_str().unwrap_or_default(),
        ])
        .status();

    if let Ok(s) = status {
        if s.success() && res_path.exists() {
            println!("cargo:rustc-link-arg={}", res_path.display());
        }
    }
}

/// Build a valid 32-bit BGRA Windows ICO file containing a 64x64 blue rounded
/// badge with a crisp white 'V' emblem.
fn build_bmp_ico(size: u32) -> Vec<u8> {
    let pixel_bytes = (size * size * 4) as usize;
    let and_row_bytes = (((size + 31) / 32) * 4) as usize;
    let and_bytes = and_row_bytes * size as usize;
    let bmp_header_size = 40usize;
    let image_size = bmp_header_size + pixel_bytes + and_bytes;

    let mut buf = Vec::with_capacity(22 + image_size);

    // ICONDIR (6 bytes)
    buf.extend_from_slice(&0u16.to_le_bytes()); // reserved
    buf.extend_from_slice(&1u16.to_le_bytes()); // type = ICO
    buf.extend_from_slice(&1u16.to_le_bytes()); // count = 1

    // ICONDIRENTRY (16 bytes)
    buf.push(if size >= 256 { 0 } else { size as u8 });
    buf.push(if size >= 256 { 0 } else { size as u8 });
    buf.push(0); // color count
    buf.push(0); // reserved
    buf.extend_from_slice(&1u16.to_le_bytes()); // planes
    buf.extend_from_slice(&32u16.to_le_bytes()); // bpp
    buf.extend_from_slice(&(image_size as u32).to_le_bytes());
    buf.extend_from_slice(&22u32.to_le_bytes()); // offset

    // BITMAPINFOHEADER (40 bytes) — height is 2*size for ICO (XOR + AND)
    buf.extend_from_slice(&40u32.to_le_bytes());
    buf.extend_from_slice(&(size as i32).to_le_bytes());
    buf.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // planes
    buf.extend_from_slice(&32u16.to_le_bytes()); // bit count
    buf.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    buf.extend_from_slice(&((pixel_bytes + and_bytes) as u32).to_le_bytes());
    buf.extend_from_slice(&0i32.to_le_bytes());
    buf.extend_from_slice(&0i32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());

    // Pixel data (bottom-up BGRA)
    let bg = [0x00_u8, 0x78, 0xD4];
    let fg = [0xFF_u8, 0xFF, 0xFF];
    for y in (0..size).rev() {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let half = size as f32 * 0.5;
            let cx = (px - half).abs();
            let cy = (py - half).abs();
            let r = 14.0;
            let qx = (cx - (half - r)).max(0.0);
            let qy = (cy - (half - r)).max(0.0);
            if qx * qx + qy * qy > r * r {
                buf.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let d = dist_seg(px, py, 18.0, 18.0, 32.0, 46.0)
                .min(dist_seg(px, py, 32.0, 46.0, 46.0, 18.0));
            let (r_c, g_c, b_c) = if d < 4.8 {
                let t = ((4.8 - d) / 1.5).clamp(0.0, 1.0);
                (
                    (bg[0] as f32 + (fg[0] as f32 - bg[0] as f32) * t).round() as u8,
                    (bg[1] as f32 + (fg[1] as f32 - bg[1] as f32) * t).round() as u8,
                    (bg[2] as f32 + (fg[2] as f32 - bg[2] as f32) * t).round() as u8,
                )
            } else {
                (bg[0], bg[1], bg[2])
            };
            // BGRA order
            buf.extend_from_slice(&[b_c, g_c, r_c, 255]);
        }
    }

    // AND mask (all zeros since alpha channel handles transparency)
    buf.resize(buf.len() + and_bytes, 0);
    buf
}

fn dist_seg(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (vx, vy) = (bx - ax, by - ay);
    let (wx, wy) = (px - ax, py - ay);
    let len_sq = vx * vx + vy * vy;
    let t = if len_sq > 0.0 {
        ((wx * vx + wy * vy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (dx, dy) = (px - (ax + t * vx), py - (ay + t * vy));
    (dx * dx + dy * dy).sqrt()
}
