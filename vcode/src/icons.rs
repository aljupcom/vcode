//! Crisp vector icons drawn with `egui::Painter` (zero font-glyph dependency).
//!
//! Covers Activity Bar icons, Explorer toolbar icons, folder/chevron icons,
//! and color-coded file-type icons inspired by VS Code.

use std::path::Path;

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Ui, Vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ActivityIcon {
    Explorer,
    Search,
    Outline,
    Vault,
    Ai,
    Command,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SmallIcon {
    OpenFolder,
    NewFile,
    NewFolder,
    UpDir,
    Locate,
    Refresh,
    CollapseAll,
    Close,
    Plus,
    Sessions,
    Sliders,
    SendArrow,
    StopSquare,
}

/// Paint a 20x20 VS Code-style vector icon for the Activity Bar.
pub fn paint_activity_icon(ui: &Ui, rect: Rect, kind: ActivityIcon, color: Color32) {
    let p = ui.painter();
    let c = rect.center();
    let s = Stroke::new(1.5_f32, color);

    match kind {
        ActivityIcon::Explorer => {
            let back = Rect::from_center_size(c + Vec2::new(2.5, -2.5), Vec2::new(11.0, 14.0));
            p.rect_stroke(back, CornerRadius::same(1), s, egui::StrokeKind::Inside);
            let front = Rect::from_center_size(c + Vec2::new(-2.0, 2.0), Vec2::new(11.0, 14.0));
            p.rect_filled(front, CornerRadius::same(1), ui.visuals().panel_fill);
            p.rect_stroke(front, CornerRadius::same(1), s, egui::StrokeKind::Inside);
            p.line_segment(
                [
                    Pos2::new(front.left() + 3.0, front.top() + 5.0),
                    Pos2::new(front.right() - 3.0, front.top() + 5.0),
                ],
                Stroke::new(1.1_f32, color),
            );
            p.line_segment(
                [
                    Pos2::new(front.left() + 3.0, front.top() + 8.5),
                    Pos2::new(front.right() - 4.5, front.top() + 8.5),
                ],
                Stroke::new(1.1_f32, color),
            );
        }
        ActivityIcon::Search => {
            let lens = c + Vec2::new(-2.0, -2.0);
            p.circle_stroke(lens, 6.0, s);
            p.line_segment(
                [lens + Vec2::new(4.3, 4.3), lens + Vec2::new(9.2, 9.2)],
                Stroke::new(1.8_f32, color),
            );
        }
        ActivityIcon::Outline => {
            // Hierarchical Symbols / Outline tree icon
            p.rect_stroke(
                Rect::from_center_size(c + Vec2::new(-5.0, -5.5), Vec2::new(5.0, 4.0)),
                CornerRadius::same(1),
                s,
                egui::StrokeKind::Inside,
            );
            p.line_segment([c + Vec2::new(-1.0, -5.5), c + Vec2::new(7.0, -5.5)], s);
            p.line_segment([c + Vec2::new(-5.0, -3.5), c + Vec2::new(-5.0, 5.5)], s);
            p.line_segment([c + Vec2::new(-5.0, 0.5), c + Vec2::new(-1.0, 0.5)], s);
            p.line_segment([c + Vec2::new(-5.0, 5.5), c + Vec2::new(-1.0, 5.5)], s);
            p.circle_filled(c + Vec2::new(1.2, 0.5), 1.6, color);
            p.line_segment([c + Vec2::new(3.8, 0.5), c + Vec2::new(7.5, 0.5)], s);
            p.circle_filled(c + Vec2::new(1.2, 5.5), 1.6, color);
            p.line_segment([c + Vec2::new(3.8, 5.5), c + Vec2::new(7.5, 5.5)], s);
        }
        ActivityIcon::Vault => {
            let pts = [
                c + Vec2::new(0.0, -8.5),
                c + Vec2::new(7.5, -5.5),
                c + Vec2::new(6.8, 1.5),
                c + Vec2::new(0.0, 8.5),
                c + Vec2::new(-6.8, 1.5),
                c + Vec2::new(-7.5, -5.5),
            ];
            for i in 0..pts.len() {
                p.line_segment([pts[i], pts[(i + 1) % pts.len()]], s);
            }
            p.line_segment([c + Vec2::new(-2.8, 0.2), c + Vec2::new(-0.5, 2.6)], s);
            p.line_segment([c + Vec2::new(-0.5, 2.6), c + Vec2::new(3.5, -2.2)], s);
        }
        ActivityIcon::Ai => {
            let pts = [
                c + Vec2::new(0.0, -8.5),
                c + Vec2::new(2.3, -2.3),
                c + Vec2::new(8.5, 0.0),
                c + Vec2::new(2.3, 2.3),
                c + Vec2::new(0.0, 8.5),
                c + Vec2::new(-2.3, 2.3),
                c + Vec2::new(-8.5, 0.0),
                c + Vec2::new(-2.3, -2.3),
            ];
            for i in 0..pts.len() {
                p.line_segment([pts[i], pts[(i + 1) % pts.len()]], s);
            }
            p.circle_filled(c + Vec2::new(6.5, -6.5), 1.4, color);
        }
        ActivityIcon::Command => {
            let box_r = Rect::from_center_size(c, Vec2::new(17.0, 14.0));
            p.rect_stroke(box_r, CornerRadius::same(2), s, egui::StrokeKind::Inside);
            let x = box_r.left() + 4.0;
            let y = box_r.center().y;
            p.line_segment([Pos2::new(x, y - 3.0), Pos2::new(x + 3.5, y)], s);
            p.line_segment([Pos2::new(x + 3.5, y), Pos2::new(x, y + 3.0)], s);
            p.line_segment(
                [Pos2::new(x + 5.5, y + 3.0), Pos2::new(x + 10.0, y + 3.0)],
                s,
            );
        }
        ActivityIcon::Settings => {
            p.circle_stroke(c, 5.2, s);
            p.circle_stroke(c, 2.0, Stroke::new(1.3_f32, color));
            for i in 0..8 {
                let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
                let dir = Vec2::new(angle.cos(), angle.sin());
                p.line_segment([c + dir * 5.6, c + dir * 8.2], Stroke::new(2.0_f32, color));
            }
        }
    }
}

/// Draw a small 20x20 clickable vector icon button (for sidebars/toolbars).
pub fn small_icon_button(ui: &mut Ui, kind: SmallIcon, tooltip: &str, color: Color32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
    let draw_color = if resp.hovered() {
        Color32::WHITE
    } else {
        color
    };
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(4),
            ui.visuals().widgets.hovered.bg_fill,
        );
    }

    let p = ui.painter();
    let c = rect.center();
    let s = Stroke::new(1.3_f32, draw_color);

    match kind {
        SmallIcon::OpenFolder => {
            let body = Rect::from_center_size(c + Vec2::new(0.0, 1.5), Vec2::new(12.0, 8.0));
            p.rect_stroke(body, CornerRadius::same(1), s, egui::StrokeKind::Inside);
            p.line_segment(
                [
                    Pos2::new(body.left(), body.top()),
                    Pos2::new(body.left() + 4.5, body.top() - 2.2),
                ],
                s,
            );
            p.line_segment(
                [
                    Pos2::new(body.left() + 4.5, body.top() - 2.2),
                    Pos2::new(body.left() + 7.5, body.top()),
                ],
                s,
            );
        }
        SmallIcon::NewFile => {
            let page = Rect::from_center_size(c + Vec2::new(-1.0, 0.0), Vec2::new(9.5, 12.0));
            p.rect_stroke(page, CornerRadius::same(1), s, egui::StrokeKind::Inside);
            let plus = c + Vec2::new(4.2, -3.5);
            p.line_segment([plus + Vec2::new(-2.3, 0.0), plus + Vec2::new(2.3, 0.0)], s);
            p.line_segment([plus + Vec2::new(0.0, -2.3), plus + Vec2::new(0.0, 2.3)], s);
        }
        SmallIcon::NewFolder => {
            let body = Rect::from_center_size(c + Vec2::new(-0.5, 1.5), Vec2::new(11.0, 7.5));
            p.rect_stroke(body, CornerRadius::same(1), s, egui::StrokeKind::Inside);
            p.line_segment(
                [
                    Pos2::new(body.left(), body.top()),
                    Pos2::new(body.left() + 4.0, body.top() - 2.0),
                ],
                s,
            );
            let plus = c + Vec2::new(4.5, -3.5);
            p.line_segment([plus + Vec2::new(-2.2, 0.0), plus + Vec2::new(2.2, 0.0)], s);
            p.line_segment([plus + Vec2::new(0.0, -2.2), plus + Vec2::new(0.0, 2.2)], s);
        }
        SmallIcon::UpDir => {
            p.line_segment([c + Vec2::new(0.0, 4.5), c + Vec2::new(0.0, -4.0)], s);
            p.line_segment([c + Vec2::new(-3.5, -0.5), c + Vec2::new(0.0, -4.0)], s);
            p.line_segment([c + Vec2::new(3.5, -0.5), c + Vec2::new(0.0, -4.0)], s);
        }
        SmallIcon::Locate => {
            p.circle_stroke(c, 4.2, s);
            p.circle_filled(c, 1.3, draw_color);
            p.line_segment([c + Vec2::new(-6.5, 0.0), c + Vec2::new(-4.2, 0.0)], s);
            p.line_segment([c + Vec2::new(4.2, 0.0), c + Vec2::new(6.5, 0.0)], s);
            p.line_segment([c + Vec2::new(0.0, -6.5), c + Vec2::new(0.0, -4.2)], s);
            p.line_segment([c + Vec2::new(0.0, 4.2), c + Vec2::new(0.0, 6.5)], s);
        }
        SmallIcon::Refresh => {
            p.circle_stroke(c, 5.0, s);
            p.line_segment([c + Vec2::new(2.5, -5.5), c + Vec2::new(5.5, -4.5)], s);
            p.line_segment([c + Vec2::new(5.5, -4.5), c + Vec2::new(4.5, -1.5)], s);
        }
        SmallIcon::CollapseAll => {
            p.line_segment([c + Vec2::new(-5.0, -2.5), c + Vec2::new(5.0, -2.5)], s);
            p.line_segment([c + Vec2::new(-5.0, 2.5), c + Vec2::new(5.0, 2.5)], s);
        }
        SmallIcon::Close => {
            p.line_segment([c + Vec2::new(-4.0, -4.0), c + Vec2::new(4.0, 4.0)], s);
            p.line_segment([c + Vec2::new(4.0, -4.0), c + Vec2::new(-4.0, 4.0)], s);
        }
        SmallIcon::Plus => {
            p.line_segment([c + Vec2::new(-4.5, 0.0), c + Vec2::new(4.5, 0.0)], s);
            p.line_segment([c + Vec2::new(0.0, -4.5), c + Vec2::new(0.0, 4.5)], s);
        }
        SmallIcon::Sessions => {
            for dy in [-3.5_f32, 0.0, 3.5] {
                p.line_segment([c + Vec2::new(-4.5, dy), c + Vec2::new(4.5, dy)], s);
            }
        }
        SmallIcon::Sliders => {
            for dy in [-3.5_f32, 0.0, 3.5] {
                p.line_segment([c + Vec2::new(-5.0, dy), c + Vec2::new(5.0, dy)], s);
            }
            p.circle_filled(c + Vec2::new(-1.5, -3.5), 1.6, draw_color);
            p.circle_filled(c + Vec2::new(2.0, 0.0), 1.6, draw_color);
            p.circle_filled(c + Vec2::new(-2.0, 3.5), 1.6, draw_color);
        }
        SmallIcon::SendArrow => {
            p.line_segment([c + Vec2::new(0.0, 4.5), c + Vec2::new(0.0, -4.5)], s);
            p.line_segment([c + Vec2::new(-3.5, -1.0), c + Vec2::new(0.0, -4.5)], s);
            p.line_segment([c + Vec2::new(3.5, -1.0), c + Vec2::new(0.0, -4.5)], s);
        }
        SmallIcon::StopSquare => {
            let sq = Rect::from_center_size(c, Vec2::splat(7.5));
            p.rect_filled(sq, CornerRadius::same(1), draw_color);
        }
    }

    resp.on_hover_text(tooltip).clicked()
}

/// Paint a crisp 14x14 folder or color-coded file icon inside the Explorer tree or tab bar.
pub fn paint_tree_icon(ui: &mut Ui, path: &Path, is_dir: bool, expanded: bool, dim: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(15.0, 14.0), Sense::hover());
    paint_tree_icon_at(ui.painter(), rect, path, is_dir, expanded, dim);
}

/// Paint a crisp folder or color-coded file icon at an explicit `Rect` (for full-row clickable tree items).
pub fn paint_tree_icon_at(
    p: &egui::Painter,
    rect: Rect,
    path: &Path,
    is_dir: bool,
    expanded: bool,
    dim: Color32,
) {
    let c = rect.center();

    if is_dir {
        let folder_color = if expanded {
            Color32::from_rgb(0xDC, 0xB6, 0x7A)
        } else {
            Color32::from_rgb(0xC0, 0x95, 0x53)
        };
        let tab = Rect::from_min_size(
            Pos2::new(rect.left() + 1.0, rect.top() + 2.0),
            Vec2::new(5.5, 2.5),
        );
        p.rect_filled(tab, CornerRadius::same(1), folder_color);
        let body = Rect::from_min_size(
            Pos2::new(rect.left() + 1.0, rect.top() + 4.0),
            Vec2::new(12.5, 8.5),
        );
        if expanded {
            p.rect_stroke(
                body,
                CornerRadius::same(1),
                Stroke::new(1.3_f32, folder_color),
                egui::StrokeKind::Inside,
            );
        } else {
            p.rect_filled(body, CornerRadius::same(1), folder_color);
        }
    } else {
        let accent = file_accent_color(path, dim);
        let page = Rect::from_center_size(c, Vec2::new(10.5, 12.5));
        p.rect_stroke(
            page,
            CornerRadius::same(1),
            Stroke::new(1.2_f32, accent),
            egui::StrokeKind::Inside,
        );
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(page.left() + 2.0, page.bottom() - 4.2),
                Pos2::new(page.right() - 2.0, page.bottom() - 2.0),
            ),
            CornerRadius::ZERO,
            accent,
        );
    }
}

/// Paint the superintelligence-inspired geometric Quantum `V` neural brand emblem.
pub fn paint_brand_logo(ui: &mut Ui, size: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    paint_brand_logo_at(ui.painter(), rect);
    resp
}

/// Paint the Quantum `V` neural brand emblem at an explicit `Rect`.
pub fn paint_brand_logo_at(p: &egui::Painter, rect: Rect) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let r = s * 0.48;

    let cyan = Color32::from_rgb(0x38, 0xBD, 0xF8);
    let violet = Color32::from_rgb(0x81, 0x8C, 0xF8);
    let core_white = Color32::from_rgb(0xE0, 0xF2, 0xFE);
    let bg = Color32::from_rgb(0x0D, 0x13, 0x22);

    // Subtle outer neural halo for larger sizes
    if s >= 32.0 {
        p.circle_stroke(
            c,
            r * 1.12,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0x38, 0xBD, 0xF8, 42)),
        );
        p.circle_stroke(
            c,
            r * 1.28,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0x81, 0x8C, 0xF8, 24)),
        );
    }

    // Rounded obsidian quantum badge
    let badge = Rect::from_center_size(c, Vec2::splat(r * 1.92));
    let cr = (s * 0.22).round().clamp(3.0, 14.0) as u8;
    p.rect_filled(badge, CornerRadius::same(cr), bg);
    p.rect_stroke(
        badge,
        CornerRadius::same(cr),
        Stroke::new((s * 0.055).clamp(1.0, 2.2), Color32::from_rgba_unmultiplied(0x38, 0xBD, 0xF8, 170)),
        egui::StrokeKind::Inside,
    );

    // Geometric folded `V` neural wings (left cyan, right violet)
    let sw = (s * 0.115).clamp(1.7, 5.2);
    let left_top = c + Vec2::new(-r * 0.44, -r * 0.34);
    let apex = c + Vec2::new(0.0, r * 0.44);
    let right_top = c + Vec2::new(r * 0.44, -r * 0.34);

    p.line_segment([left_top, apex], Stroke::new(sw, cyan));
    p.line_segment([apex, right_top], Stroke::new(sw, violet));

    // Superintelligence 4-point neural spark centered above the `V`
    let spark_c = c + Vec2::new(0.0, -r * 0.30);
    let sp = r * 0.22;
    let spark_sw = (s * 0.065).clamp(1.1, 2.6);
    p.line_segment(
        [spark_c + Vec2::new(0.0, -sp), spark_c + Vec2::new(0.0, sp)],
        Stroke::new(spark_sw, core_white),
    );
    p.line_segment(
        [spark_c + Vec2::new(-sp, 0.0), spark_c + Vec2::new(sp, 0.0)],
        Stroke::new(spark_sw, core_white),
    );
    p.circle_filled(spark_c, (s * 0.055).clamp(1.0, 2.6), core_white);
    p.circle_filled(apex, (s * 0.05).clamp(1.0, 2.2), cyan);
}

/// Paint a crisp chevron arrow (`>` or `v`) at an explicit `Rect`.
pub fn paint_chevron_at(
    p: &egui::Painter,
    rect: Rect,
    is_dir: bool,
    expanded: bool,
    color: Color32,
) {
    if !is_dir {
        return;
    }
    let c = rect.center();
    let s = Stroke::new(1.5_f32, color);
    if expanded {
        p.line_segment([c + Vec2::new(-3.2, -1.6), c + Vec2::new(0.0, 2.2)], s);
        p.line_segment([c + Vec2::new(0.0, 2.2), c + Vec2::new(3.2, -1.6)], s);
    } else {
        p.line_segment([c + Vec2::new(-1.6, -3.2), c + Vec2::new(2.2, 0.0)], s);
        p.line_segment([c + Vec2::new(2.2, 0.0), c + Vec2::new(-1.6, 3.2)], s);
    }
}

fn file_accent_color(path: &Path, fallback: Color32) -> Color32 {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        let lower = name.to_ascii_lowercase();
        if lower == "dockerfile" || lower == "containerfile" {
            return Color32::from_rgb(0x24, 0x96, 0xED);
        }
        if lower == "cargo.toml" {
            return Color32::from_rgb(0xDE, 0xA5, 0x84);
        }
        if lower == "package.json" {
            return Color32::from_rgb(0x41, 0xB8, 0x83);
        }
        if lower == ".gitignore" || lower == ".env" {
            return Color32::from_rgb(0xF0, 0x50, 0x32);
        }
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    match ext.as_deref() {
        Some("rs") => Color32::from_rgb(0xDE, 0xA5, 0x84),
        Some("js" | "mjs" | "cjs" | "jsx") => Color32::from_rgb(0xF1, 0xE0, 0x5A),
        Some("ts" | "tsx") => Color32::from_rgb(0x31, 0x78, 0xC6),
        Some("py" | "pyw") => Color32::from_rgb(0x35, 0x72, 0xA5),
        Some("html" | "htm") => Color32::from_rgb(0xE3, 0x4C, 0x26),
        Some("css" | "scss" | "less") => Color32::from_rgb(0x56, 0x3D, 0x7C),
        Some("json" | "jsonc" | "toml" | "yaml" | "yml") => Color32::from_rgb(0xCB, 0xCB, 0x41),
        Some("md" | "markdown") => Color32::from_rgb(0x51, 0x9A, 0xBA),
        Some("c" | "h" | "cpp" | "hpp" | "cc") => Color32::from_rgb(0x65, 0x9A, 0xD2),
        Some("go") => Color32::from_rgb(0x00, 0xAD, 0xD8),
        Some("php") => Color32::from_rgb(0x77, 0x7B, 0xB4),
        Some("sql") => Color32::from_rgb(0xE3, 0x8C, 0x00),
        Some("sh" | "ps1" | "bat" | "cmd") => Color32::from_rgb(0x89, 0xE0, 0x51),
        _ => fallback,
    }
}
