//! Real filesystem workspace loader, UTF-8 editor I/O, dirty tracking, and cursor helpers.

use astra_widgets::{TextInputState, TreeNode, TreeViewState};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_FILE_BYTES: u64 = 512 * 1024;
const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    ".build",
    ".gradle",
    "DerivedData",
    "__pycache__",
];

/// Represents an open local workspace directory on disk.
pub struct DiskWorkspace {
    pub root: PathBuf,
    pub tree: TreeViewState,
    pub paths_by_id: BTreeMap<String, PathBuf>,
    pub searchable_files: Vec<(String, String)>,
    pub dirty_files: BTreeSet<String>,
}

impl DiskWorkspace {
    /// Scans `root` up to 4 levels deep (bounded for instant startup).
    pub fn open(root: PathBuf) -> Self {
        let mut nodes = Vec::new();
        let mut paths_by_id = BTreeMap::new();
        let mut searchable_files = Vec::new();
        scan_dir(
            &root,
            &root,
            0,
            4,
            &mut nodes,
            &mut paths_by_id,
            &mut searchable_files,
        );
        Self {
            root,
            tree: TreeViewState::new(nodes),
            paths_by_id,
            searchable_files,
            dirty_files: BTreeSet::new(),
        }
    }

    /// Reads a UTF-8 file by workspace node ID (capped at 512 KB).
    pub fn load_file(&self, id: &str) -> Result<String, String> {
        let path = self
            .paths_by_id
            .get(id)
            .ok_or_else(|| format!("Unknown file id: {id}"))?;
        let meta = fs::metadata(path).map_err(|e| format!("metadata failed: {e}"))?;
        if meta.len() > MAX_FILE_BYTES {
            return Err(format!(
                "// File too large for preview ({} KB > 512 KB)\n",
                meta.len() / 1024
            ));
        }
        fs::read_to_string(path).map_err(|e| format!("// Cannot open as UTF-8: {e}\n"))
    }

    /// Saves `content` back to disk and clears its dirty flag.
    pub fn save_file(&mut self, id: &str, content: &str) -> Result<(), String> {
        let path = self
            .paths_by_id
            .get(id)
            .ok_or_else(|| format!("Unknown file id: {id}"))?;
        fs::write(path, content).map_err(|e| format!("save failed: {e}"))?;
        self.dirty_files.remove(id);
        Ok(())
    }

    /// Case-insensitive substring filter over all indexed workspace files for Quick Open.
    pub fn search_files(&self, query: &str, limit: usize) -> Vec<(String, String)> {
        let q = query.trim().to_ascii_lowercase();
        self.searchable_files
            .iter()
            .filter(|(rel, label)| {
                q.is_empty()
                    || rel.to_ascii_lowercase().contains(&q)
                    || label.to_ascii_lowercase().contains(&q)
            })
            .take(limit)
            .cloned()
            .collect()
    }

    pub fn file_extension(&self, id: &str) -> &str {
        self.paths_by_id
            .get(id)
            .and_then(|p| p.extension())
            .and_then(|e| e.to_str())
            .unwrap_or("")
    }

    pub fn display_name(&self, id: &str) -> String {
        self.paths_by_id
            .get(id)
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or(id)
            .to_string()
    }
}

fn scan_dir(
    root: &Path,
    dir: &Path,
    depth: usize,
    max_depth: usize,
    nodes: &mut Vec<TreeNode>,
    paths_by_id: &mut BTreeMap<String, PathBuf>,
    searchable: &mut Vec<(String, String)>,
) {
    if depth > max_depth || nodes.len() > 2500 {
        return;
    }
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = read_dir.filter_map(|e| e.ok().map(|x| x.path())).collect();
    entries.sort_by_key(|p| (!p.is_dir(), p.file_name().map(|n| n.to_ascii_lowercase())));

    for path in entries {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') && name != ".github" {
            continue;
        }
        let is_dir = path.is_dir();
        if is_dir && SKIP_DIRS.contains(&name) {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .to_string();
        nodes.push(TreeNode {
            id: rel.clone(),
            label: name.to_string(),
            is_dir,
            depth,
            expanded: depth == 0 && is_dir,
        });
        paths_by_id.insert(rel.clone(), path.clone());
        if is_dir {
            scan_dir(
                root,
                &path,
                depth + 1,
                max_depth,
                nodes,
                paths_by_id,
                searchable,
            );
        } else {
            searchable.push((rel, name.to_string()));
        }
    }
}

/// Positions `input`'s cursor at 1-based `(target_line, target_col)`.
pub fn set_cursor_line_col(input: &mut TextInputState, target_line: usize, target_col: usize) {
    let target_l = target_line.max(1);
    let target_c = target_col.max(1);
    let mut byte_offset = 0usize;

    for (cur_line, segment) in (1usize..).zip(input.text.split('\n')) {
        if cur_line == target_l {
            let char_idx = target_c - 1;
            let rel_byte = segment
                .char_indices()
                .nth(char_idx)
                .map_or(segment.len(), |(idx, _)| idx);
            input.cursor = (byte_offset + rel_byte).min(input.text.len());
            return;
        }
        byte_offset += segment.len() + 1;
    }
    input.cursor = input.text.len();
}

pub fn move_cursor_vertical(input: &mut TextInputState, delta: isize) {
    let (line, col) = input.line_col();
    let total_lines = input.text.split('\n').count();
    let next_line = (line as isize + delta).clamp(1, total_lines as isize) as usize;
    set_cursor_line_col(input, next_line, col);
}
