//! Find / replace state and matching logic.

use std::hash::{Hash, Hasher};
use std::ops::Range;

use regex::{Regex, RegexBuilder};

#[derive(Default)]
pub struct FindState {
    pub open: bool,
    pub replace_open: bool,
    pub query: String,
    pub replacement: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub matches: Vec<Range<usize>>,
    pub current: usize,
    pub error: Option<String>,
    pub focus_query: bool,
    pub focus_replace: bool,
    /// A match that the editor should select and scroll to.
    pub jump: Option<Range<usize>>,
    /// Hash of the inputs used for the current match list.
    pub last_key: u64,
    jumped: bool,
}

impl FindState {
    pub fn key(&self, tab_id: u64, revision: u64) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        tab_id.hash(&mut hasher);
        revision.hash(&mut hasher);
        self.query.hash(&mut hasher);
        self.case_sensitive.hash(&mut hasher);
        self.whole_word.hash(&mut hasher);
        self.current.hash(&mut hasher);
        hasher.finish()
    }

    pub fn recompute(&mut self, text: &str) {
        self.matches.clear();
        self.error = None;

        if self.query.is_empty() {
            self.current = 0;
            self.jumped = false;
            return;
        }

        let pattern = if self.whole_word {
            format!(r"\b(?:{})\b", regex::escape(&self.query))
        } else {
            regex::escape(&self.query)
        };

        let regex: Result<Regex, _> = RegexBuilder::new(&pattern)
            .case_insensitive(!self.case_sensitive)
            .unicode(true)
            .build();

        match regex {
            Ok(regex) => {
                self.matches = regex.find_iter(text).map(|m| m.range()).collect();
                if self.matches.is_empty() {
                    self.current = 0;
                } else {
                    self.current = self.current.min(self.matches.len() - 1);
                }
            }
            Err(error) => {
                self.error = Some(error.to_string());
                self.current = 0;
            }
        }
    }

    pub fn current_range(&self) -> Option<Range<usize>> {
        self.matches.get(self.current).cloned()
    }

    pub fn next_match(&mut self) {
        let len = self.matches.len();
        if len == 0 {
            return;
        }
        if !self.jumped {
            self.current = 0;
            self.jumped = true;
        } else {
            self.current = (self.current + 1) % len;
        }
        self.jump = Some(self.matches[self.current].clone());
    }

    pub fn previous_match(&mut self) {
        let len = self.matches.len();
        if len == 0 {
            return;
        }
        if !self.jumped {
            self.current = len - 1;
            self.jumped = true;
        } else {
            self.current = (self.current + len - 1) % len;
        }
        self.jump = Some(self.matches[self.current].clone());
    }

    pub fn reset_navigation(&mut self) {
        self.jumped = false;
        self.current = 0;
    }

    /// Replace the currently selected match. Returns true if anything changed.
    pub fn replace_current(&mut self, text: &mut String) -> bool {
        let Some(range) = self.current_range() else {
            return false;
        };
        text.replace_range(range, &self.replacement);
        self.jumped = true;
        true
    }

    /// Replace every match. Returns the number of replacements.
    pub fn replace_all(&mut self, text: &mut String) -> usize {
        let mut count = 0;
        for range in self.matches.iter().rev() {
            text.replace_range(range.clone(), &self.replacement);
            count += 1;
        }
        self.jumped = true;
        count
    }

    pub fn status(&self) -> String {
        if self.query.is_empty() {
            "No results".to_owned()
        } else if self.matches.is_empty() {
            "No results".to_owned()
        } else {
            format!("{} of {}", self.current + 1, self.matches.len())
        }
    }
}

/// A single line match returned by workspace-wide search (`Ctrl+Shift+F`).
#[derive(Debug, Clone)]
pub struct WorkspaceMatch {
    pub path: std::path::PathBuf,
    pub rel_path: String,
    pub line: usize,
    pub preview: String,
}

/// Search text files under `root` for `query` (bounded for instant UI response).
pub fn search_workspace(
    root: &std::path::Path,
    query: &str,
    case_sensitive: bool,
    show_hidden: bool,
    max_results: usize,
) -> Vec<WorkspaceMatch> {
    let mut results = Vec::new();
    if query.is_empty() {
        return results;
    }
    let needle = if case_sensitive {
        query.to_owned()
    } else {
        query.to_lowercase()
    };
    walk_search(root, root, &needle, case_sensitive, show_hidden, max_results, 0, &mut results);
    results
}

#[allow(clippy::too_many_arguments)]
fn walk_search(
    root: &std::path::Path,
    dir: &std::path::Path,
    needle: &str,
    case_sensitive: bool,
    show_hidden: bool,
    max_results: usize,
    depth: usize,
    results: &mut Vec<WorkspaceMatch>,
) {
    if depth > 16 || results.len() >= max_results {
        return;
    }
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        if results.len() >= max_results {
            return;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        if crate::explorer::is_ignored(&name) {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            walk_search(
                root,
                &path,
                needle,
                case_sensitive,
                show_hidden,
                max_results,
                depth + 1,
                results,
            );
        } else if file_type.is_file() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.len() > 2 * 1024 * 1024 {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            let rel_path = path
                .strip_prefix(root)
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| name.clone());
            for (idx, line) in content.lines().enumerate() {
                let matched = if case_sensitive {
                    line.contains(needle)
                } else {
                    line.to_lowercase().contains(needle)
                };
                if matched {
                    let trimmed = line.trim();
                    let preview: String = trimmed.chars().take(100).collect();
                    results.push(WorkspaceMatch {
                        path: path.clone(),
                        rel_path: rel_path.clone(),
                        line: idx + 1,
                        preview,
                    });
                    if results.len() >= max_results {
                        return;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finder(query: &str) -> FindState {
        let mut state = FindState {
            open: true,
            query: query.to_owned(),
            replacement: "X".to_owned(),
            ..Default::default()
        };
        state.recompute("alpha Beta alpha ALPHA alphabet");
        state
    }

    #[test]
    fn finds_case_insensitively_by_default() {
        let state = finder("alpha");
        assert_eq!(state.matches.len(), 4);
    }

    #[test]
    fn case_sensitive_search_works() {
        let mut state = finder("alpha");
        state.case_sensitive = true;
        state.recompute("alpha Beta alpha ALPHA alphabet");
        assert_eq!(state.matches.len(), 3);
    }

    #[test]
    fn whole_word_search_works() {
        let mut state = finder("alpha");
        state.whole_word = true;
        state.recompute("alpha Beta alpha ALPHA alphabet");
        assert_eq!(state.matches.len(), 3);
    }

    #[test]
    fn navigation_wraps() {
        let mut state = finder("alpha");
        state.next_match();
        assert_eq!(state.current, 0);
        state.next_match();
        assert_eq!(state.current, 1);
        state.previous_match();
        assert_eq!(state.current, 0);
        state.previous_match();
        assert_eq!(state.current, 3);
    }

    #[test]
    fn replace_all_replaces_every_match() {
        let mut state = finder("alpha");
        let mut text = "alpha Beta alpha ALPHA alphabet".to_owned();
        let count = state.replace_all(&mut text);
        assert_eq!(count, 4);
        assert_eq!(text, "X Beta X X Xbet");
    }

    #[test]
    fn replace_current_replaces_only_current() {
        let mut state = finder("alpha");
        state.next_match();
        let mut text = "alpha Beta alpha".to_owned();
        assert!(state.replace_current(&mut text));
        assert_eq!(text, "X Beta alpha");
    }
}
