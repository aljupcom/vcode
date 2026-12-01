//! Syntax highlighting, powered by `syntect` (Sublime Text grammars/themes).
//!
//! The editor keeps a [`RenderCache`] per tab. A layout job (and the resulting
//! galley) is rebuilt only when the text, theme, font, wrap width, or search
//! highlights actually change, which keeps typing smooth even in large files.

use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use eframe::egui::{
    self, Color32, FontId, Galley, Stroke, TextFormat, text::LayoutJob,
};
use syntect::easy::HighlightLines;
use syntect::highlighting::{FontStyle, Style, ThemeSet};
use syntect::parsing::{SyntaxSet, SyntaxReference};
use syntect::util::LinesWithEndings;

use crate::theme::Theme;

/// Extra background colours for search results.
pub struct FindMarks<'a> {
    pub ranges: &'a [Range<usize>],
    pub current: Option<Range<usize>>,
    pub match_bg: Color32,
    pub current_bg: Color32,
}

pub struct Highlighter {
    syntax_set: SyntaxSet,
    theme_set: ThemeSet,
    syntax_names: Vec<String>,
}

impl Highlighter {
    pub fn new() -> Self {
        let syntax_set = SyntaxSet::load_defaults_newlines();
        let theme_set = ThemeSet::load_defaults();
        let mut syntax_names: Vec<String> = syntax_set
            .syntaxes()
            .iter()
            .map(|syntax| syntax.name.clone())
            .collect();
        syntax_names.sort_by_key(|name| name.to_lowercase());
        syntax_names.dedup();
        Self {
            syntax_set,
            theme_set,
            syntax_names,
        }
    }

    pub fn syntax_names(&self) -> &[String] {
        &self.syntax_names
    }

    pub fn plain_text(&self) -> String {
        self.syntax_set.find_syntax_plain_text().name.clone()
    }

    /// Guess a syntax from the file name, then from a shebang line.
    pub fn detect_syntax(&self, path: Option<&Path>, text: &str) -> String {
        if let Some(path) = path {
            if let Some(ext) = path.extension().and_then(|ext| ext.to_str()) {
                if let Some(syntax) = self.syntax_set.find_syntax_by_extension(ext) {
                    return syntax.name.clone();
                }
            }

            if let Some(file_name) = path.file_name().and_then(|name| name.to_str()) {
                let lower = file_name.to_ascii_lowercase();
                let special = match lower.as_str() {
                    "cargo.toml" | "cargo.lock" => Some("TOML"),
                    "dockerfile" | "containerfile" => Some("Dockerfile"),
                    "makefile" | "gnumakefile" => Some("Makefile"),
                    "cmakelists.txt" => Some("CMake"),
                    ".gitignore" | ".dockerignore" => Some("Git Ignore"),
                    "gemfile" | "rakefile" => Some("Ruby"),
                    _ => None,
                };
                if let Some(name) = special {
                    if let Some(syntax) = self.syntax_set.find_syntax_by_name(name) {
                        return syntax.name.clone();
                    }
                }
                if let Some(syntax) = self.syntax_set.find_syntax_by_extension(file_name) {
                    return syntax.name.clone();
                }
            }
        }

        if let Some(first_line) = text.lines().next() {
            if first_line.starts_with("#!") {
                if let Some(syntax) = self.syntax_set.find_syntax_by_first_line(first_line) {
                    return syntax.name.clone();
                }
            }
        }

        self.plain_text()
    }

    fn syntax(&self, name: &str) -> &SyntaxReference {
        self.syntax_set
            .find_syntax_by_name(name)
            .unwrap_or_else(|| self.syntax_set.find_syntax_plain_text())
    }

    fn theme(&self, name: &str) -> &syntect::highlighting::Theme {
        self.theme_set
            .themes
            .get(name)
            .or_else(|| self.theme_set.themes.get("base16-ocean.dark"))
            .unwrap_or_else(|| {
                self.theme_set
                    .themes
                    .values()
                    .next()
                    .expect("syntect ships with default themes")
            })
    }

    /// Build a coloured layout job for the whole buffer.
    pub fn build_job(
        &self,
        text: &str,
        syntax_name: &str,
        theme: &Theme,
        font_size: f32,
        wrap_width: f32,
        marks: Option<&FindMarks<'_>>,
    ) -> LayoutJob {
        let syntax = self.syntax(syntax_name);
        let syntect_theme = self.theme(theme.syntect);
        let fallback = syntect_theme
            .settings
            .foreground
            .map(|color| Color32::from_rgb(color.r, color.g, color.b))
            .unwrap_or(theme.text);

        let mut job = LayoutJob::default();
        job.wrap.max_width = wrap_width;
        job.wrap.break_anywhere = false;
        job.break_on_newline = true;

        let line_height = (font_size * 1.5).round();
        let mut highlighter = HighlightLines::new(syntax, syntect_theme);
        let mut byte_offset = 0usize;

        for line in LinesWithEndings::from(text) {
            let ranges = highlighter.highlight_line(line, &self.syntax_set);
            let ranges = match ranges {
                Ok(ranges) => ranges,
                Err(_) => vec![(Style::default(), line)],
            };

            for (style, piece) in ranges {
                if piece.is_empty() {
                    continue;
                }
                let start = byte_offset;
                let end = start + piece.len();
                byte_offset = end;

                let color = Color32::from_rgb(
                    style.foreground.r,
                    style.foreground.g,
                    style.foreground.b,
                );
                let format = TextFormat {
                    font_id: FontId::monospace(font_size),
                    line_height: Some(line_height),
                    color,
                    italics: style.font_style.contains(FontStyle::ITALIC),
                    underline: if style.font_style.contains(FontStyle::UNDERLINE) {
                        Stroke::new(1.0_f32, color)
                    } else {
                        Stroke::NONE
                    },
                    ..Default::default()
                };

                let piece_str = &text[start..end];
                if crate::arabic::contains_arabic(piece_str) {
                    let shaped = crate::arabic::shape_code_span_1to1(piece_str);
                    match marks {
                        Some(marks) => append_shaped_with_marks(
                            &mut job, piece_str, &shaped, start, end, &format, marks,
                        ),
                        None => job.append(&shaped, 0.0, format),
                    }
                } else {
                    match marks {
                        Some(marks) => append_with_marks(&mut job, text, start, end, &format, marks),
                        None => job.append(piece_str, 0.0, format),
                    }
                }
            }
        }

        // A completely empty buffer still needs a place for the caret.
        if job.text.is_empty() {
            job.append(
                "",
                0.0,
                TextFormat {
                    font_id: FontId::monospace(font_size),
                    line_height: Some(line_height),
                    color: fallback,
                    ..Default::default()
                },
            );
        }

        job
    }
}

fn append_with_marks(
    job: &mut LayoutJob,
    text: &str,
    start: usize,
    end: usize,
    format: &TextFormat,
    marks: &FindMarks<'_>,
) {
    if start >= end {
        return;
    }

    let mut cursor = start;
    let mut index = marks.ranges.partition_point(|range| range.end <= start);
    while index < marks.ranges.len() {
        let range = &marks.ranges[index];
        if range.start >= end {
            break;
        }
        let overlap_start = range.start.max(start);
        let overlap_end = range.end.min(end);
        if overlap_start > cursor {
            job.append(&text[cursor..overlap_start], 0.0, format.clone());
        }
        if overlap_end > overlap_start {
            let mut highlighted = format.clone();
            highlighted.background = if marks.current.as_ref() == Some(range) {
                marks.current_bg
            } else {
                marks.match_bg
            };
            highlighted.expand_bg = 0.0;
            job.append(&text[overlap_start..overlap_end], 0.0, highlighted);
        }
        cursor = cursor.max(overlap_end);
        index += 1;
    }

    if cursor < end {
        job.append(&text[cursor..end], 0.0, format.clone());
    }
}

fn append_shaped_with_marks(
    job: &mut LayoutJob,
    raw_piece: &str,
    shaped_piece: &str,
    start: usize,
    end: usize,
    format: &TextFormat,
    marks: &FindMarks<'_>,
) {
    if start >= end {
        return;
    }
    let shaped_chars: Vec<char> = shaped_piece.chars().collect();
    let byte_to_char = |abs_byte: usize| -> usize {
        let rel = abs_byte.saturating_sub(start).min(raw_piece.len());
        raw_piece[..rel].chars().count().min(shaped_chars.len())
    };

    let mut cursor = start;
    let mut index = marks.ranges.partition_point(|range| range.end <= start);
    while index < marks.ranges.len() {
        let range = &marks.ranges[index];
        if range.start >= end {
            break;
        }
        let overlap_start = range.start.max(start);
        let overlap_end = range.end.min(end);
        if overlap_start > cursor {
            let c0 = byte_to_char(cursor);
            let c1 = byte_to_char(overlap_start);
            let seg: String = shaped_chars[c0..c1].iter().collect();
            job.append(&seg, 0.0, format.clone());
        }
        if overlap_end > overlap_start {
            let mut highlighted = format.clone();
            highlighted.background = if marks.current.as_ref() == Some(range) {
                marks.current_bg
            } else {
                marks.match_bg
            };
            highlighted.expand_bg = 0.0;
            let c0 = byte_to_char(overlap_start);
            let c1 = byte_to_char(overlap_end);
            let seg: String = shaped_chars[c0..c1].iter().collect();
            job.append(&seg, 0.0, highlighted);
        }
        cursor = cursor.max(overlap_end);
        index += 1;
    }

    if cursor < end {
        let c0 = byte_to_char(cursor);
        let seg: String = shaped_chars[c0..].iter().collect();
        job.append(&seg, 0.0, format.clone());
    }
}

#[derive(Clone, PartialEq, Eq)]
struct CacheKey {
    revision: u64,
    theme: String,
    syntax: String,
    font_bits: u32,
    wrap_bits: u32,
    find_key: u64,
}

/// Per-tab highlight/layout cache.
#[derive(Default)]
pub struct RenderCache {
    key: Option<CacheKey>,
    job: Option<LayoutJob>,
    galley: Option<Arc<Galley>>,
}

impl RenderCache {
    pub fn invalidate(&mut self) {
        self.key = None;
        self.job = None;
        self.galley = None;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ensure(
        &mut self,
        ui: &egui::Ui,
        text: &str,
        revision: u64,
        highlighter: &Highlighter,
        syntax: &str,
        theme: &Theme,
        font_size: f32,
        wrap: bool,
        wrap_width: f32,
        find: Option<&FindMarks<'_>>,
        find_key: u64,
    ) -> Arc<Galley> {
        let wrap_width = if wrap {
            wrap_width.max(120.0).round()
        } else {
            f32::INFINITY
        };

        let key = CacheKey {
            revision,
            theme: theme.key.to_owned(),
            syntax: syntax.to_owned(),
            font_bits: font_size.to_bits(),
            wrap_bits: wrap_width.to_bits(),
            find_key,
        };

        if self.key.as_ref() != Some(&key) {
            self.job = Some(highlighter.build_job(
                text,
                syntax,
                theme,
                font_size,
                wrap_width,
                find,
            ));
            self.key = Some(key);
            self.galley = None;
        }

        if self.galley.is_none() {
            let job = self.job.as_ref().expect("job was just built").clone();
            self.galley = Some(ui.fonts(|fonts| fonts.layout_job(job)));
        }

        self.galley
            .as_ref()
            .expect("galley was just built")
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Theme;

    #[test]
    fn detects_common_languages() {
        let highlighter = Highlighter::new();
        assert_eq!(
            highlighter.detect_syntax(Some(Path::new("main.rs")), ""),
            "Rust"
        );
        assert_eq!(
            highlighter.detect_syntax(Some(Path::new("script.py")), ""),
            "Python"
        );
        assert_eq!(
            highlighter.detect_syntax(Some(Path::new("style.css")), ""),
            "CSS"
        );
    }

    #[test]
    fn builds_a_job_for_rust() {
        let highlighter = Highlighter::new();
        let theme = Theme::by_key("vcode Dark");
        let job = highlighter.build_job(
            "fn main() {\n    println!(\"hello\");\n}\n",
            "Rust",
            theme,
            14.0,
            f32::INFINITY,
            None,
        );
        assert!(job.text.contains("println"));
        assert!(!job.sections.is_empty());
    }

    #[test]
    fn marks_are_applied() {
        let highlighter = Highlighter::new();
        let theme = Theme::by_key("vcode Dark");
        let text = "let x = 1;\n";
        let ranges = vec![4..5];
        let marks = FindMarks {
            ranges: &ranges,
            current: Some(4..5),
            match_bg: Color32::YELLOW,
            current_bg: Color32::RED,
        };
        let job = highlighter.build_job(
            text,
            "Rust",
            theme,
            14.0,
            f32::INFINITY,
            Some(&marks),
        );
        assert_eq!(job.text, text);
        assert!(job
            .sections
            .iter()
            .any(|section| section.format.background == Color32::RED));
    }
}
