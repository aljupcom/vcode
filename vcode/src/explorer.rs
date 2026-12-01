//! Fast, IDE-grade workspace folder & file explorer with live filtering,
//! active-file reveal, parent/subfolder navigation, and Git branch detection.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct TreeRow {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    pub is_dir: bool,
    pub child_count: usize,
}

#[derive(Default)]
pub struct Explorer {
    pub root: Option<PathBuf>,
    pub expanded: HashSet<PathBuf>,
    pub selected: Option<PathBuf>,
    pub rows: Vec<TreeRow>,
    pub show_hidden: bool,
    pub filter: String,
}

impl Explorer {
    pub fn open(&mut self, root: PathBuf, show_hidden: bool) {
        self.root = Some(root);
        self.expanded.clear();
        self.selected = None;
        self.show_hidden = show_hidden;
        self.rebuild();
    }

    pub fn close(&mut self) {
        self.root = None;
        self.expanded.clear();
        self.selected = None;
        self.rows.clear();
        self.filter.clear();
    }

    pub fn set_show_hidden(&mut self, show_hidden: bool) {
        if self.show_hidden != show_hidden {
            self.show_hidden = show_hidden;
            self.rebuild();
        }
    }

    pub fn set_filter(&mut self, filter: String) {
        if self.filter != filter {
            self.filter = filter;
            self.rebuild();
        }
    }

    pub fn root_name(&self) -> String {
        self.root
            .as_deref()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                self.root
                    .as_deref()
                    .and_then(|p| p.to_str())
                    .unwrap_or("Workspace")
            })
            .to_owned()
    }

    /// Navigate up to the parent directory of the current workspace root.
    pub fn go_up(&mut self) -> Option<PathBuf> {
        let cur = self.root.clone()?;
        let parent = cur.parent()?.to_path_buf();
        if parent == cur {
            return None;
        }
        self.expanded.insert(cur.clone());
        self.root = Some(parent.clone());
        self.selected = Some(cur);
        self.rebuild();
        Some(parent)
    }

    /// Expand all ancestor directories of `file_path` inside the workspace and select it.
    pub fn reveal_path(&mut self, file_path: &Path) -> bool {
        let Some(root) = self.root.clone() else {
            return false;
        };
        if !file_path.starts_with(&root) {
            return false;
        }
        let mut cur = file_path.parent();
        while let Some(dir) = cur {
            if !dir.starts_with(&root) || dir == root {
                break;
            }
            self.expanded.insert(dir.to_path_buf());
            cur = dir.parent();
        }
        self.selected = Some(file_path.to_path_buf());
        if !self.filter.is_empty() {
            self.filter.clear();
        }
        self.rebuild();
        true
    }

    /// Directory where "New File" or "New Folder" should create items based on current selection.
    pub fn active_target_dir(&self) -> Option<PathBuf> {
        let root = self.root.as_ref()?;
        if let Some(sel) = &self.selected {
            if sel.is_dir() && sel.starts_with(root) {
                return Some(sel.clone());
            }
            if let Some(parent) = sel.parent() {
                if parent.starts_with(root) {
                    return Some(parent.to_path_buf());
                }
            }
        }
        Some(root.clone())
    }

    pub fn toggle(&mut self, path: &Path) {
        if !self.expanded.remove(path) {
            self.expanded.insert(path.to_path_buf());
        }
        self.rebuild();
    }

    pub fn collapse_all(&mut self) {
        self.expanded.clear();
        self.rebuild();
    }

    pub fn refresh(&mut self) {
        self.rebuild();
    }

    /// List immediate sibling entries `(name, path, is_dir)` inside `dir` for interactive Breadcrumbs.
    pub fn list_dir_entries(dir: &Path, show_hidden: bool) -> Vec<(String, PathBuf, bool)> {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut entries = Vec::new();
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            if is_ignored(&name) {
                continue;
            }
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            entries.push((name, entry.path(), ft.is_dir()));
        }
        entries.sort_by(|a, b| {
            b.2.cmp(&a.2)
                .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
        });
        entries
    }

    /// Collect all non-ignored files under the opened workspace for Quick Open (`Ctrl+P`).
    pub fn collect_files(&self, limit: usize) -> Vec<(String, PathBuf)> {
        let mut out = Vec::new();
        let Some(root) = self.root.as_deref() else {
            return out;
        };
        self.walk_files(root, root, 0, limit, &mut out);
        out
    }

    fn walk_files(
        &self,
        root: &Path,
        dir: &Path,
        depth: usize,
        limit: usize,
        out: &mut Vec<(String, PathBuf)>,
    ) {
        if depth > 16 || out.len() >= limit {
            return;
        }
        let Ok(read_dir) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in read_dir.flatten() {
            if out.len() >= limit {
                return;
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if !self.show_hidden && name.starts_with('.') {
                continue;
            }
            if is_ignored(&name) {
                continue;
            }
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                self.walk_files(root, &path, depth + 1, limit, out);
            } else if ft.is_file() {
                let rel = path
                    .strip_prefix(root)
                    .map(|p| p.display().to_string())
                    .unwrap_or(name);
                out.push((rel, path));
            }
        }
    }

    pub fn rebuild(&mut self) {
        self.rows.clear();
        let Some(root) = self.root.clone() else {
            return;
        };
        let q = self.filter.trim().to_lowercase();
        if q.is_empty() {
            self.push_dir(&root, 0, 0);
        } else {
            // Flat/filtered fast results across workspace matching `q`
            let files = self.collect_files(600);
            for (rel, path) in files {
                if rel.to_lowercase().contains(&q) {
                    self.rows.push(TreeRow {
                        path,
                        name: rel,
                        depth: 0,
                        is_dir: false,
                        child_count: 0,
                    });
                    if self.rows.len() >= 200 {
                        break;
                    }
                }
            }
        }
    }

    fn push_dir(&mut self, dir: &Path, depth: usize, recursion: usize) {
        if recursion > 32 {
            return;
        }
        let entries = Self::list_dir_entries(dir, self.show_hidden);
        for (name, path, is_dir) in entries {
            let child_count = if is_dir {
                std::fs::read_dir(&path)
                    .map(|rd| rd.flatten().take(100).count())
                    .unwrap_or(0)
            } else {
                0
            };
            self.rows.push(TreeRow {
                path: path.clone(),
                name,
                depth,
                is_dir,
                child_count,
            });
            if is_dir && self.expanded.contains(&path) {
                self.push_dir(&path, depth + 1, recursion + 1);
            }
        }
    }
}

/// Read the active Git branch name from `<root>/.git/HEAD` (zero subprocess overhead).
pub fn detect_git_branch(root: &Path) -> Option<String> {
    let head = std::fs::read_to_string(root.join(".git").join("HEAD")).ok()?;
    let trimmed = head.trim();
    if let Some(branch) = trimmed.strip_prefix("ref: refs/heads/") {
        Some(branch.to_owned())
    } else if trimmed.len() >= 7 {
        Some(trimmed[..7].to_owned())
    } else {
        None
    }
}

pub fn is_ignored(name: &str) -> bool {
    matches!(
        name,
        "target"
            | "node_modules"
            | ".git"
            | ".svn"
            | ".hg"
            | "__pycache__"
            | ".next"
            | ".cache"
            | ".venv"
            | "venv"
            | ".pytest_cache"
            | ".mypy_cache"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn tree_lists_directories_first_and_reveals_nested_file() {
        let root = std::env::temp_dir().join(format!(
            "vcode-explorer-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src").join("api")).unwrap();
        let nested = root.join("src").join("api").join("routes.rs");
        fs::write(&nested, "pub fn init() {}").unwrap();
        fs::write(root.join("main.rs"), "fn main() {}").unwrap();
        fs::write(root.join("Cargo.toml"), "").unwrap();

        let mut explorer = Explorer::default();
        explorer.open(root.clone(), false);
        assert_eq!(explorer.rows.len(), 3);
        assert!(explorer.rows[0].is_dir);
        assert_eq!(explorer.rows[0].name, "src");

        assert!(explorer.reveal_path(&nested));
        assert!(explorer.rows.iter().any(|r| r.path == nested));

        let _ = fs::remove_dir_all(&root);
    }
}
