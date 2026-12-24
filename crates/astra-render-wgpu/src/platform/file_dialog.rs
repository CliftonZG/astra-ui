//! Native desktop file dialog adapter implementing [`astra_platform::FileDialogPort`].
//!
//! Includes non-blocking `spawn_*` helpers so callers never stall the UI or event loop.

use astra_platform::FileDialogPort;
use std::sync::mpsc::{self, Receiver};
use std::thread;

/// Native file dialog implementation backed by `osascript` on macOS.
#[derive(Debug, Default, Clone, Copy)]
pub struct NativeFileDialogPort;

impl NativeFileDialogPort {
    /// Creates a new native file dialog adapter.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Spawns a non-blocking file picker on a worker thread and returns a result receiver.
    #[must_use]
    pub fn spawn_pick_file(&self, title: String) -> Receiver<Option<String>> {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(run_pick_file(&title));
        });
        rx
    }

    /// Spawns a non-blocking save dialog on a worker thread and returns a result receiver.
    #[must_use]
    pub fn spawn_save_file(&self, title: String, default_name: String) -> Receiver<Option<String>> {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(run_save_file(&title, &default_name));
        });
        rx
    }

    /// Spawns a non-blocking directory picker on a worker thread and returns a result receiver.
    #[must_use]
    pub fn spawn_pick_directory(&self, title: String) -> Receiver<Option<String>> {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(run_pick_directory(&title));
        });
        rx
    }
}

impl FileDialogPort for NativeFileDialogPort {
    fn pick_file(&self, title: &str) -> Option<String> {
        run_pick_file(title)
    }

    fn save_file(&self, title: &str, default_name: &str) -> Option<String> {
        run_save_file(title, default_name)
    }

    fn pick_directory(&self, title: &str) -> Option<String> {
        run_pick_directory(title)
    }
}

#[cfg(target_os = "macos")]
fn escape_applescript_string(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' | '\r' => out.push(' '),
            other => out.push(other),
        }
    }
    out
}

#[cfg(target_os = "macos")]
fn run_osascript(script: &str) -> Option<String> {
    let output = std::process::Command::new("osascript")
        .args(["-e", script])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8(output.stdout).ok()?;
    let trimmed = path.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

#[cfg(target_os = "macos")]
fn run_pick_file(title: &str) -> Option<String> {
    let prompt = escape_applescript_string(title);
    let script = format!("POSIX path of (choose file with prompt \"{prompt}\")");
    run_osascript(&script)
}

#[cfg(target_os = "macos")]
fn run_save_file(title: &str, default_name: &str) -> Option<String> {
    let prompt = escape_applescript_string(title);
    let name = escape_applescript_string(default_name);
    let script = format!(
        "POSIX path of (choose file name with prompt \"{prompt}\" default name \"{name}\")"
    );
    run_osascript(&script)
}

#[cfg(target_os = "macos")]
fn run_pick_directory(title: &str) -> Option<String> {
    let prompt = escape_applescript_string(title);
    let script = format!("POSIX path of (choose folder with prompt \"{prompt}\")");
    run_osascript(&script)
}

#[cfg(not(target_os = "macos"))]
fn run_pick_file(_title: &str) -> Option<String> {
    None
}

#[cfg(not(target_os = "macos"))]
fn run_save_file(_title: &str, _default_name: &str) -> Option<String> {
    None
}

#[cfg(not(target_os = "macos"))]
fn run_pick_directory(_title: &str) -> Option<String> {
    None
}
