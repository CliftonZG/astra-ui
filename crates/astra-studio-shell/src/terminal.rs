//! Non-blocking background terminal runner communicating over an `mpsc` channel.
//! Keeps the UI/event loop completely free of synchronous subprocess waits.

use astra_widgets::TextInputState;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;

enum TermMsg {
    Line(String),
    Done(i32),
}

/// Non-blocking integrated command runner attached to the bottom dock.
pub struct TerminalPane {
    pub cwd: PathBuf,
    pub lines: Vec<String>,
    pub input: TextInputState,
    pub running: bool,
    rx: Option<Receiver<TermMsg>>,
}

impl TerminalPane {
    pub fn new(cwd: PathBuf) -> Self {
        Self {
            cwd,
            lines: vec![
                "Astra UI Integrated Terminal (non-blocking worker)".into(),
                "Try: ls, git status -s, cargo --version".into(),
            ],
            input: TextInputState::new(""),
            running: false,
            rx: None,
        }
    }

    /// Spawns a command on a background thread without blocking the UI thread.
    pub fn run_command(&mut self, cmd: &str) {
        let trimmed = cmd.trim();
        if trimmed.is_empty() {
            return;
        }
        self.lines.push(format!("$ {trimmed}"));
        let (tx, rx) = mpsc::channel();
        let cwd = self.cwd.clone();
        let owned = trimmed.to_string();
        self.running = true;
        self.rx = Some(rx);

        thread::spawn(move || {
            let mut child = match Command::new("sh")
                .arg("-c")
                .arg(&owned)
                .current_dir(&cwd)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(TermMsg::Line(format!("spawn error: {e}")));
                    let _ = tx.send(TermMsg::Done(-1));
                    return;
                }
            };

            if let Some(stdout) = child.stdout.take() {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    if tx.send(TermMsg::Line(line)).is_err() {
                        break;
                    }
                }
            }
            if let Some(stderr) = child.stderr.take() {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    if tx.send(TermMsg::Line(line)).is_err() {
                        break;
                    }
                }
            }
            let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
            let _ = tx.send(TermMsg::Done(code));
        });
    }

    /// Drains any newly arrived worker output without blocking. Returns `true` if updated.
    pub fn poll(&mut self) -> bool {
        let Some(ref rx) = self.rx else {
            return false;
        };
        let mut changed = false;
        while let Ok(msg) = rx.try_recv() {
            changed = true;
            match msg {
                TermMsg::Line(line) => {
                    self.lines.push(line);
                    if self.lines.len() > 200 {
                        self.lines.drain(0..self.lines.len() - 200);
                    }
                }
                TermMsg::Done(code) => {
                    self.running = false;
                    if code != 0 {
                        self.lines.push(format!("[exit {code}]"));
                    }
                }
            }
        }
        if !self.running {
            self.rx = None;
        }
        changed
    }
}
