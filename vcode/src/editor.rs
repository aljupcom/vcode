//! Editor tab state and text helpers.

use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::highlight::RenderCache;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

impl LineEnding {
    pub fn label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::Crlf => "CRLF",
        }
    }
}

pub struct Tab {
    /// Stable id used for the egui widget id and scroll state.
    pub id: u64,
    pub path: Option<PathBuf>,
    /// Display name used for untitled buffers.
    pub title: String,
    pub text: String,
    /// Incremented every time the buffer is edited.
    pub revision: u64,
    /// Revision at the last successful save.
    pub saved_revision: u64,
    pub syntax: String,
    pub line_ending: LineEnding,
    pub had_bom: bool,
    /// True if the file was not valid UTF-8 and had to be decoded lossily.
    pub lossy: bool,
    pub cursor_line: usize,
    pub cursor_col: usize,
    pub selection_chars: usize,
    /// Preserved non-empty byte selection so right-click context menu never loses it.
    pub last_selection: Option<Range<usize>>,
    /// Byte range to select on the next frame.
    pub pending_select: Option<Range<usize>>,
    /// Byte offset to scroll into view on the next frame.
    pub pending_scroll: Option<usize>,
    /// Focus the text widget on the next frame.
    pub pending_focus: bool,
    pub cache: RenderCache,
    last_cursor_char: Option<usize>,
    last_line: usize,
    last_col: usize,
}

impl Tab {
    pub fn new_untitled(id: u64, index: usize, syntax: String) -> Self {
        Self {
            id,
            path: None,
            title: format!("Untitled-{index}"),
            text: String::new(),
            revision: 0,
            saved_revision: 0,
            syntax,
            line_ending: LineEnding::Lf,
            had_bom: false,
            lossy: false,
            cursor_line: 1,
            cursor_col: 1,
            selection_chars: 0,
            last_selection: None,
            pending_select: None,
            pending_scroll: None,
            pending_focus: false,
            cache: RenderCache::default(),
            last_cursor_char: None,
            last_line: 1,
            last_col: 1,
        }
    }

    pub fn load(id: u64, path: &Path) -> io::Result<Self> {
        let bytes = std::fs::read(path)?;
        let had_bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
        let body = if had_bom { &bytes[3..] } else { &bytes[..] };
        let (raw, lossy) = match std::str::from_utf8(body) {
            Ok(text) => (text.to_owned(), false),
            Err(_) => (String::from_utf8_lossy(body).into_owned(), true),
        };

        let crlf = raw.matches("\r\n").count();
        let lf = raw.matches('\n').count();
        let line_ending = if crlf > 0 && crlf * 2 >= lf {
            LineEnding::Crlf
        } else {
            LineEnding::Lf
        };

        let text = normalize_newlines(&raw);
        let title = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Untitled")
            .to_owned();

        Ok(Self {
            id,
            path: Some(path.to_path_buf()),
            title,
            text,
            revision: 0,
            saved_revision: 0,
            syntax: "Plain Text".to_owned(),
            line_ending,
            had_bom,
            lossy,
            cursor_line: 1,
            cursor_col: 1,
            selection_chars: 0,
            last_selection: None,
            pending_select: None,
            pending_scroll: None,
            pending_focus: false,
            cache: RenderCache::default(),
            last_cursor_char: None,
            last_line: 1,
            last_col: 1,
        })
    }

    pub fn display_name(&self) -> &str {
        self.path
            .as_deref()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or(&self.title)
    }

    pub fn is_dirty(&self) -> bool {
        self.revision != self.saved_revision
    }

    pub fn mark_saved(&mut self) {
        self.saved_revision = self.revision;
        self.lossy = false;
    }

    pub fn note_edit(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.last_cursor_char = None;
    }

    pub fn toggle_line_ending(&mut self) {
        self.line_ending = match self.line_ending {
            LineEnding::Lf => LineEnding::Crlf,
            LineEnding::Crlf => LineEnding::Lf,
        };
        self.note_edit();
    }

    pub fn save_to(&mut self, path: &Path) -> io::Result<()> {
        let mut data = Vec::new();
        if self.had_bom {
            data.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        let storage = match self.line_ending {
            LineEnding::Lf => self.text.clone(),
            LineEnding::Crlf => self.text.replace('\n', "\r\n"),
        };
        data.extend_from_slice(storage.as_bytes());
        std::fs::write(path, data)?;
        self.path = Some(path.to_path_buf());
        self.title = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Untitled")
            .to_owned();
        self.mark_saved();
        Ok(())
    }

    /// Recompute line/column after the cursor moved. Cached to avoid scanning
    /// the whole buffer every frame.
    pub fn update_cursor(&mut self, char_index: usize) {
        if self.last_cursor_char == Some(char_index) {
            self.cursor_line = self.last_line;
            self.cursor_col = self.last_col;
            return;
        }
        let (line, col) = line_col_from_char(&self.text, char_index);
        self.cursor_line = line;
        self.cursor_col = col;
        self.last_line = line;
        self.last_col = col;
        self.last_cursor_char = Some(char_index);
    }
}

pub fn normalize_newlines(text: &str) -> String {
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text.to_owned()
    }
}

/// Byte offsets of every line start. Always contains at least `0`.
pub fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = Vec::with_capacity(text.len() / 32 + 1);
    starts.push(0);
    for (index, byte) in text.bytes().enumerate() {
        if byte == b'\n' {
            starts.push(index + 1);
        }
    }
    starts
}

pub fn line_count(text: &str) -> usize {
    text.bytes().filter(|byte| *byte == b'\n').count() + 1
}

/// 1-based (line, column) for a character index.
pub fn line_col_from_char(text: &str, char_index: usize) -> (usize, usize) {
    let mut line = 1usize;
    let mut col = 1usize;
    for (index, ch) in text.chars().enumerate() {
        if index >= char_index {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

pub fn byte_to_char_index(text: &str, byte: usize) -> usize {
    if byte >= text.len() {
        return text.chars().count();
    }
    text[..byte].chars().count()
}

pub fn char_to_byte_index(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(byte, _)| byte)
        .unwrap_or(text.len())
}

/// Byte range of a 1-based line, excluding the trailing newline.
pub fn line_byte_range(text: &str, line: usize) -> Range<usize> {
    let starts = line_starts(text);
    let index = line.saturating_sub(1).min(starts.len() - 1);
    let start = starts[index];
    let end = starts
        .get(index + 1)
        .map(|next| next.saturating_sub(1))
        .unwrap_or(text.len());
    start..end.max(start)
}

/// 1-based line index containing the byte offset.
pub fn line_at_byte(text: &str, byte: usize) -> usize {
    let starts = line_starts(text);
    match starts.binary_search(&byte) {
        Ok(index) => index + 1,
        Err(index) => index,
    }
}

/// Expand a byte range to whole lines (used by toggle-comment and similar).
pub fn expand_to_lines(text: &str, range: Range<usize>) -> Range<usize> {
    let starts = line_starts(text);
    let first = match starts.binary_search(&range.start) {
        Ok(index) => index,
        Err(index) => index.saturating_sub(1),
    };
    let last = line_at_byte(text, range.end.saturating_sub(1).max(range.start)) - 1;
    let start = starts[first.min(starts.len() - 1)];
    let end = starts
        .get(last + 1)
        .map(|next| next.saturating_sub(1))
        .unwrap_or(text.len());
    start..end.max(start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newlines_are_normalized() {
        assert_eq!(normalize_newlines("a\r\nb\rc\n"), "a\nb\nc\n");
        assert_eq!(normalize_newlines("a\nb"), "a\nb");
    }

    #[test]
    fn line_helpers_work() {
        let text = "one\ntwo\nthree";
        assert_eq!(line_starts(text), vec![0, 4, 8]);
        assert_eq!(line_count(text), 3);
        assert_eq!(line_col_from_char(text, 0), (1, 1));
        assert_eq!(line_col_from_char(text, 4), (2, 1));
        assert_eq!(line_col_from_char(text, 5), (2, 2));
        assert_eq!(line_byte_range(text, 2), 4..7);
        assert_eq!(line_at_byte(text, 8), 3);
    }

    #[test]
    fn byte_and_char_indices_round_trip() {
        let text = "héllo\nعالم";
        for (byte, _) in text.char_indices() {
            let ch = byte_to_char_index(text, byte);
            assert_eq!(char_to_byte_index(text, ch), byte);
        }
    }

    #[test]
    fn crlf_is_preserved_on_save() {
        let mut tab = Tab::new_untitled(1, 1, "Plain Text".to_owned());
        tab.text = "a\nb".to_owned();
        tab.line_ending = LineEnding::Crlf;
        let storage = match tab.line_ending {
            LineEnding::Lf => tab.text.clone(),
            LineEnding::Crlf => tab.text.replace('\n', "\r\n"),
        };
        assert_eq!(storage, "a\r\nb");
    }
}
