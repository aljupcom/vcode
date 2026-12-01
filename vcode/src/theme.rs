//! Colour themes for vcode.
//!
//! Includes VS Code's official Dark Modern and Light Modern palettes alongside
//! classic themes, each paired with a matching syntect syntax theme.

use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub key: &'static str,
    pub name: &'static str,
    /// Theme name inside `syntect::highlighting::ThemeSet::load_defaults`.
    pub syntect: &'static str,
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub input_bg: Color32,
    pub text: Color32,
    pub active_text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub border: Color32,
    pub selection: Color32,
    pub current_line: Color32,
    pub find_match: Color32,
    pub find_current: Color32,
}

pub const THEMES: &[Theme] = &[
    // Superintelligence flagship theme: deep obsidian surfaces with electric cyan neural accents
    Theme {
        key: "Quantum Obsidian",
        name: "Quantum Obsidian (AI)",
        syntect: "base16-ocean.dark",
        dark: true,
        bg: Color32::from_rgb(0x0B, 0x0E, 0x14),
        panel: Color32::from_rgb(0x0F, 0x13, 0x1C),
        input_bg: Color32::from_rgb(0x16, 0x1C, 0x28),
        text: Color32::from_rgb(0xD0, 0xD8, 0xE8),
        active_text: Color32::from_rgb(0xF3, 0xF6, 0xFC),
        dim: Color32::from_rgb(0x72, 0x80, 0x9B),
        accent: Color32::from_rgb(0x38, 0xBD, 0xF8),
        border: Color32::from_rgb(0x1E, 0x26, 0x36),
        selection: Color32::from_rgb(0x1B, 0x3B, 0x5A),
        current_line: Color32::from_rgb(0x13, 0x19, 0x26),
        find_match: Color32::from_rgb(0x3B, 0x32, 0x18),
        find_current: Color32::from_rgb(0x6E, 0x56, 0x14),
    },
    // Deep indigo-violet superintelligence theme
    Theme {
        key: "Neural Midnight",
        name: "Neural Midnight (Violet)",
        syntect: "base16-ocean.dark",
        dark: true,
        bg: Color32::from_rgb(0x0D, 0x0B, 0x16),
        panel: Color32::from_rgb(0x12, 0x0F, 0x1F),
        input_bg: Color32::from_rgb(0x1B, 0x17, 0x2E),
        text: Color32::from_rgb(0xD6, 0xD2, 0xEC),
        active_text: Color32::from_rgb(0xF7, 0xF5, 0xFF),
        dim: Color32::from_rgb(0x7D, 0x76, 0x9E),
        accent: Color32::from_rgb(0xA7, 0x8B, 0xFA),
        border: Color32::from_rgb(0x25, 0x1F, 0x3D),
        selection: Color32::from_rgb(0x2E, 0x24, 0x59),
        current_line: Color32::from_rgb(0x16, 0x12, 0x26),
        find_match: Color32::from_rgb(0x42, 0x30, 0x1A),
        find_current: Color32::from_rgb(0x7A, 0x54, 0x18),
    },
    // Official VS Code Dark Modern tokens
    Theme {
        key: "Dark Modern",
        name: "Dark Modern (VS Code)",
        syntect: "base16-ocean.dark",
        dark: true,
        bg: Color32::from_rgb(0x1F, 0x1F, 0x1F),
        panel: Color32::from_rgb(0x18, 0x18, 0x18),
        input_bg: Color32::from_rgb(0x31, 0x31, 0x31),
        text: Color32::from_rgb(0xCC, 0xCC, 0xCC),
        active_text: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        dim: Color32::from_rgb(0x86, 0x86, 0x86),
        accent: Color32::from_rgb(0x00, 0x78, 0xD4),
        border: Color32::from_rgb(0x2B, 0x2B, 0x2B),
        selection: Color32::from_rgb(0x26, 0x4F, 0x78),
        current_line: Color32::from_rgb(0x28, 0x28, 0x28),
        find_match: Color32::from_rgb(0x5A, 0x3E, 0x12),
        find_current: Color32::from_rgb(0x9E, 0x6A, 0x03),
    },
    // Official VS Code Light Modern tokens
    Theme {
        key: "Light Modern",
        name: "Light Modern (VS Code)",
        syntect: "InspiredGitHub",
        dark: false,
        bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        panel: Color32::from_rgb(0xF8, 0xF8, 0xF8),
        input_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        text: Color32::from_rgb(0x3B, 0x3B, 0x3B),
        active_text: Color32::from_rgb(0x1F, 0x1F, 0x1F),
        dim: Color32::from_rgb(0x6E, 0x76, 0x81),
        accent: Color32::from_rgb(0x00, 0x5F, 0xB8),
        border: Color32::from_rgb(0xE5, 0xE5, 0xE5),
        selection: Color32::from_rgb(0xAD, 0xD6, 0xFF),
        current_line: Color32::from_rgb(0xF3, 0xF3, 0xF3),
        find_match: Color32::from_rgb(0xFF, 0xE8, 0xA3),
        find_current: Color32::from_rgb(0xF5, 0xB8, 0x2E),
    },
    Theme {
        key: "vcode Dark",
        name: "vcode Dark",
        syntect: "base16-ocean.dark",
        dark: true,
        bg: Color32::from_rgb(0x1B, 0x1F, 0x27),
        panel: Color32::from_rgb(0x15, 0x19, 0x21),
        input_bg: Color32::from_rgb(0x23, 0x29, 0x35),
        text: Color32::from_rgb(0xD7, 0xDE, 0xEA),
        active_text: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        dim: Color32::from_rgb(0x6B, 0x7A, 0x90),
        accent: Color32::from_rgb(0x4C, 0x9A, 0xFF),
        border: Color32::from_rgb(0x2A, 0x31, 0x3D),
        selection: Color32::from_rgb(0x2B, 0x4A, 0x6E),
        current_line: Color32::from_rgb(0x22, 0x28, 0x32),
        find_match: Color32::from_rgb(0x3E, 0x3A, 0x1F),
        find_current: Color32::from_rgb(0x6B, 0x5A, 0x17),
    },
    Theme {
        key: "vcode Light",
        name: "vcode Light",
        syntect: "InspiredGitHub",
        dark: false,
        bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        panel: Color32::from_rgb(0xF3, 0xF4, 0xF6),
        input_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        text: Color32::from_rgb(0x24, 0x29, 0x2F),
        active_text: Color32::from_rgb(0x00, 0x00, 0x00),
        dim: Color32::from_rgb(0x8C, 0x95, 0x9F),
        accent: Color32::from_rgb(0x09, 0x69, 0xDA),
        border: Color32::from_rgb(0xD8, 0xDE, 0xE4),
        selection: Color32::from_rgb(0xCF, 0xE2, 0xFF),
        current_line: Color32::from_rgb(0xF6, 0xF8, 0xFA),
        find_match: Color32::from_rgb(0xFF, 0xF1, 0xB3),
        find_current: Color32::from_rgb(0xFF, 0xD3, 0x3D),
    },
    Theme {
        key: "Solarized Dark",
        name: "Solarized Dark",
        syntect: "Solarized (dark)",
        dark: true,
        bg: Color32::from_rgb(0x00, 0x2B, 0x36),
        panel: Color32::from_rgb(0x07, 0x36, 0x42),
        input_bg: Color32::from_rgb(0x09, 0x40, 0x4E),
        text: Color32::from_rgb(0x93, 0xA1, 0xA1),
        active_text: Color32::from_rgb(0xEE, 0xE8, 0xD5),
        dim: Color32::from_rgb(0x58, 0x6E, 0x75),
        accent: Color32::from_rgb(0x26, 0x8B, 0xD2),
        border: Color32::from_rgb(0x0B, 0x45, 0x53),
        selection: Color32::from_rgb(0x0F, 0x4C, 0x5C),
        current_line: Color32::from_rgb(0x04, 0x31, 0x3D),
        find_match: Color32::from_rgb(0x3C, 0x3A, 0x12),
        find_current: Color32::from_rgb(0x6E, 0x60, 0x10),
    },
    Theme {
        key: "Solarized Light",
        name: "Solarized Light",
        syntect: "Solarized (light)",
        dark: false,
        bg: Color32::from_rgb(0xFD, 0xF6, 0xE3),
        panel: Color32::from_rgb(0xEE, 0xE8, 0xD5),
        input_bg: Color32::from_rgb(0xFD, 0xF6, 0xE3),
        text: Color32::from_rgb(0x58, 0x6E, 0x75),
        active_text: Color32::from_rgb(0x07, 0x36, 0x42),
        dim: Color32::from_rgb(0x93, 0xA1, 0xA1),
        accent: Color32::from_rgb(0x26, 0x8B, 0xD2),
        border: Color32::from_rgb(0xDD, 0xD6, 0xC1),
        selection: Color32::from_rgb(0xD6, 0xE4, 0xE8),
        current_line: Color32::from_rgb(0xF7, 0xF0, 0xDD),
        find_match: Color32::from_rgb(0xF5, 0xE6, 0xA8),
        find_current: Color32::from_rgb(0xE8, 0xC8, 0x60),
    },
    Theme {
        key: "Eighties",
        name: "Eighties",
        syntect: "base16-eighties.dark",
        dark: true,
        bg: Color32::from_rgb(0x2D, 0x2D, 0x2D),
        panel: Color32::from_rgb(0x23, 0x23, 0x23),
        input_bg: Color32::from_rgb(0x36, 0x36, 0x36),
        text: Color32::from_rgb(0xD3, 0xD0, 0xC8),
        active_text: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        dim: Color32::from_rgb(0x74, 0x73, 0x69),
        accent: Color32::from_rgb(0x66, 0xD9, 0xEF),
        border: Color32::from_rgb(0x39, 0x39, 0x39),
        selection: Color32::from_rgb(0x51, 0x51, 0x51),
        current_line: Color32::from_rgb(0x33, 0x33, 0x33),
        find_match: Color32::from_rgb(0x51, 0x4A, 0x1F),
        find_current: Color32::from_rgb(0x7A, 0x6B, 0x1E),
    },
    Theme {
        key: "Mocha",
        name: "Mocha",
        syntect: "base16-mocha.dark",
        dark: true,
        bg: Color32::from_rgb(0x3B, 0x32, 0x28),
        panel: Color32::from_rgb(0x2D, 0x26, 0x20),
        input_bg: Color32::from_rgb(0x45, 0x3B, 0x30),
        text: Color32::from_rgb(0xD0, 0xC8, 0xC5),
        active_text: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        dim: Color32::from_rgb(0x7E, 0x70, 0x5F),
        accent: Color32::from_rgb(0x8A, 0xB3, 0xB5),
        border: Color32::from_rgb(0x4A, 0x3F, 0x33),
        selection: Color32::from_rgb(0x55, 0x48, 0x3B),
        current_line: Color32::from_rgb(0x42, 0x38, 0x2D),
        find_match: Color32::from_rgb(0x5B, 0x4D, 0x26),
        find_current: Color32::from_rgb(0x84, 0x6C, 0x2A),
    },
    Theme {
        key: "Ocean Light",
        name: "Ocean Light",
        syntect: "base16-ocean.light",
        dark: false,
        bg: Color32::from_rgb(0xEF, 0xF1, 0xF5),
        panel: Color32::from_rgb(0xE6, 0xE9, 0xEF),
        input_bg: Color32::from_rgb(0xF8, 0xFA, 0xFC),
        text: Color32::from_rgb(0x4F, 0x5B, 0x66),
        active_text: Color32::from_rgb(0x1F, 0x29, 0x33),
        dim: Color32::from_rgb(0x8F, 0xA0, 0xB0),
        accent: Color32::from_rgb(0x4C, 0x6A, 0x9B),
        border: Color32::from_rgb(0xD2, 0xD8, 0xE1),
        selection: Color32::from_rgb(0xC7, 0xD9, 0xF0),
        current_line: Color32::from_rgb(0xE7, 0xEB, 0xF2),
        find_match: Color32::from_rgb(0xF7, 0xE3, 0xA0),
        find_current: Color32::from_rgb(0xED, 0xC4, 0x50),
    },
    Theme {
        key: "Gruvbox",
        name: "Gruvbox",
        syntect: "base16-eighties.dark",
        dark: true,
        bg: Color32::from_rgb(0x28, 0x28, 0x28),
        panel: Color32::from_rgb(0x1D, 0x20, 0x21),
        input_bg: Color32::from_rgb(0x32, 0x30, 0x2F),
        text: Color32::from_rgb(0xEB, 0xDB, 0xB2),
        active_text: Color32::from_rgb(0xFB, 0xF1, 0xC7),
        dim: Color32::from_rgb(0x92, 0x83, 0x74),
        accent: Color32::from_rgb(0xFA, 0xBD, 0x2F),
        border: Color32::from_rgb(0x3C, 0x38, 0x36),
        selection: Color32::from_rgb(0x50, 0x49, 0x45),
        current_line: Color32::from_rgb(0x32, 0x30, 0x2F),
        find_match: Color32::from_rgb(0x54, 0x4B, 0x1E),
        find_current: Color32::from_rgb(0x7C, 0x6F, 0x2A),
    },
];

impl Theme {
    pub fn by_key(key: &str) -> &'static Theme {
        THEMES
            .iter()
            .find(|theme| theme.key.eq_ignore_ascii_case(key))
            .unwrap_or(&THEMES[0])
    }

    pub fn visuals(&self) -> Visuals {
        let mut visuals = if self.dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };

        visuals.dark_mode = self.dark;
        visuals.override_text_color = Some(self.text);
        visuals.panel_fill = self.panel;
        visuals.window_fill = self.bg;
        visuals.extreme_bg_color = self.input_bg;
        visuals.text_edit_bg_color = Some(self.input_bg);
        visuals.code_bg_color = self.current_line;
        visuals.faint_bg_color = self.current_line;
        visuals.hyperlink_color = self.accent;
        visuals.selection.bg_fill = self.selection;
        visuals.selection.stroke = Stroke::new(1.0_f32, self.accent);
        visuals.window_stroke = Stroke::new(1.0_f32, self.border);
        visuals.window_corner_radius = CornerRadius::same(6);
        visuals.menu_corner_radius = CornerRadius::same(6);
        visuals.widgets.noninteractive.bg_fill = self.panel;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text);
        visuals.widgets.inactive.bg_fill = self.input_bg;
        visuals.widgets.inactive.weak_bg_fill = self.panel;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text);
        visuals.widgets.inactive.bg_stroke = Stroke::new(
            1.0_f32,
            if self.dark {
                Color32::from_rgb(0x3C, 0x3C, 0x3C)
            } else {
                Color32::from_rgb(0xCE, 0xCE, 0xCE)
            },
        );
        visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
        visuals.widgets.hovered.bg_fill = if self.dark {
            Color32::from_rgb(0x1E, 0x29, 0x3B)
        } else {
            Color32::from_rgb(0xE8, 0xEE, 0xF6)
        };
        visuals.widgets.hovered.weak_bg_fill = visuals.widgets.hovered.bg_fill;
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.active_text);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, self.accent);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
        visuals.widgets.hovered.expansion = 0.0;
        visuals.widgets.active.bg_fill = self.selection;
        visuals.widgets.active.weak_bg_fill = self.selection;
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, self.active_text);
        visuals.widgets.active.bg_stroke = Stroke::new(1.4_f32, self.accent);
        visuals.widgets.active.corner_radius = CornerRadius::same(6);
        visuals.widgets.active.expansion = 0.0;
        visuals.widgets.open.bg_fill = self.current_line;
        visuals.widgets.open.weak_bg_fill = self.current_line;
        visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, self.active_text);
        visuals.widgets.open.bg_stroke = Stroke::new(1.2_f32, self.accent);
        visuals.widgets.open.corner_radius = CornerRadius::same(6);
        visuals
    }

    pub fn apply(&self, ctx: &egui::Context) {
        ctx.set_theme(if self.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        let visuals = self.visuals();
        ctx.style_mut(|style| {
            style.visuals = visuals;
            style.spacing.item_spacing = egui::vec2(7.0, 5.5);
            style.spacing.button_padding = egui::vec2(11.0, 5.5);
            style.spacing.interact_size = egui::vec2(40.0, 26.0);
            style.spacing.scroll.bar_width = 8.0;
            style.spacing.scroll.floating = true;
            style.animation_time = 0.08;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_has_a_syntect_theme() {
        let themes = syntect::highlighting::ThemeSet::load_defaults();
        for theme in THEMES {
            assert!(
                themes.themes.contains_key(theme.syntect),
                "missing syntect theme {}",
                theme.syntect
            );
        }
    }

    #[test]
    fn fallback_theme_is_stable() {
        assert_eq!(Theme::by_key("does-not-exist").key, THEMES[0].key);
    }
}
