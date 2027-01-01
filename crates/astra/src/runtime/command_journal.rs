//! Crash-proof Write-Ahead Log (WAL) journal adapter for [`CommandHistory`].
//!
//! Appends every executed, undone, and redone [`JournaledCommand`] to an on-disk
//! checksummed append-only log on a dedicated non-blocking background writer thread
//! (never blocking the UI thread on disk `fsync`).
//!
//! On recovery after a hard crash (`SIGKILL`, OOM abort, or power cut), [`WalJournal::open_and_recover`]
//! validates each line's FNV-1a integrity checksum, cleanly truncates any partial torn tail
//! write, and replays all verified records into [`DurableCommandHistory`].

use crate::runtime::command_history::{CommandHistory, UndoableCommand};
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

/// Serializable extension of [`UndoableCommand`] for WAL-backed crash recovery.
pub trait JournaledCommand: UndoableCommand {
    /// Stable command type tag written to the WAL (e.g. `"rename_symbol"`).
    fn kind(&self) -> &'static str;
    /// Encodes this command's state into a UTF-8 payload string (newlines are auto-escaped).
    fn encode_payload(&self) -> String;
}

/// Decodes persisted WAL records back into executable [`JournaledCommand`] instances.
pub trait CommandCodec {
    /// Reconstructs a command from its persisted `kind` tag and decoded payload string.
    fn decode(&self, kind: &str, payload: &str) -> Result<Box<dyn JournaledCommand>, String>;
}

/// Operation tag persisted in each WAL record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalOp {
    Exec,
    Undo,
    Redo,
}

impl JournalOp {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Exec => "EXEC",
            Self::Undo => "UNDO",
            Self::Redo => "REDO",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s {
            "EXEC" => Some(Self::Exec),
            "UNDO" => Some(Self::Undo),
            "REDO" => Some(Self::Redo),
            _ => None,
        }
    }
}

/// Single verified record read from a [`WalJournal`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalRecord {
    pub seq: u64,
    pub op: JournalOp,
    pub kind: String,
    pub payload: String,
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn escape_payload(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_payload(escaped: &str) -> String {
    let mut out = String::with_capacity(escaped.len());
    let mut chars = escaped.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn format_record_line(seq: u64, op: JournalOp, kind: &str, payload: &str) -> String {
    let esc = escape_payload(payload);
    let body = format!("{seq}|{}|{kind}|{esc}", op.as_str());
    let checksum = fnv1a_64(body.as_bytes());
    format!("{checksum:016x}|{body}\n")
}

fn parse_record_line(line: &str) -> Option<JournalRecord> {
    let trimmed = line.trim_end_matches(['\r', '\n']);
    let (hex_sum, body) = trimmed.split_once('|')?;
    let expected = u64::from_str_radix(hex_sum, 16).ok()?;
    if fnv1a_64(body.as_bytes()) != expected {
        return None;
    }
    let mut parts = body.splitn(4, '|');
    let seq = parts.next()?.parse::<u64>().ok()?;
    let op = JournalOp::parse(parts.next()?)?;
    let kind = parts.next()?.to_string();
    let payload = unescape_payload(parts.next()?);
    Some(JournalRecord {
        seq,
        op,
        kind,
        payload,
    })
}

/// Summary returned when opening/recovering an existing WAL file.
#[derive(Debug, Clone)]
pub struct WalRecoveryReport {
    pub records: Vec<JournalRecord>,
    pub truncated_tail_bytes: u64,
    pub next_seq: u64,
}

/// File-backed checksummed Write-Ahead Log with torn-tail recovery.
pub struct WalJournal;

impl WalJournal {
    /// Opens or creates `path`, verifies every record's FNV-1a checksum, and truncates
    /// any torn/corrupted trailing bytes left by an abrupt crash or `SIGKILL`.
    pub fn open_and_recover(path: &Path) -> io::Result<WalRecoveryReport> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(path)?;
        let total_len = file.metadata()?.len();
        let mut reader = BufReader::new(&file);
        let mut records = Vec::new();
        let mut valid_bytes: u64 = 0;
        let mut line = String::new();

        loop {
            line.clear();
            let read = reader.read_line(&mut line)?;
            if read == 0 {
                break;
            }
            if !line.ends_with('\n') {
                // Partial torn write at EOF — stop and truncate here.
                break;
            }
            match parse_record_line(&line) {
                Some(rec) => {
                    valid_bytes += read as u64;
                    records.push(rec);
                }
                None => break,
            }
        }

        let truncated_tail_bytes = total_len.saturating_sub(valid_bytes);
        if truncated_tail_bytes > 0 {
            file.set_len(valid_bytes)?;
            file.sync_data()?;
        }
        let next_seq = records.last().map_or(1, |r| r.seq + 1);
        Ok(WalRecoveryReport {
            records,
            truncated_tail_bytes,
            next_seq,
        })
    }
}

enum WriterMsg {
    Append(String),
    Flush(mpsc::SyncSender<io::Result<()>>),
    Compact(mpsc::SyncSender<io::Result<()>>),
    Shutdown,
}

/// Non-blocking background WAL writer so UI mutations never stall on disk `fsync`.
struct AsyncWalWriter {
    tx: Sender<WriterMsg>,
    worker: Option<JoinHandle<()>>,
}

impl AsyncWalWriter {
    fn spawn(path: PathBuf) -> io::Result<Self> {
        let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
        let (tx, rx) = mpsc::channel::<WriterMsg>();
        let worker = thread::Builder::new()
            .name("astra-wal-writer".into())
            .spawn(move || {
                while let Ok(msg) = rx.recv() {
                    match msg {
                        WriterMsg::Append(line) => {
                            let _ = file.write_all(line.as_bytes());
                            let _ = file.sync_data();
                        }
                        WriterMsg::Flush(ack) => {
                            let _ = ack.send(file.sync_data());
                        }
                        WriterMsg::Compact(ack) => {
                            let res = File::create(&path).and_then(|f| {
                                f.sync_data()?;
                                file = OpenOptions::new().append(true).open(&path)?;
                                Ok(())
                            });
                            let _ = ack.send(res);
                        }
                        WriterMsg::Shutdown => break,
                    }
                }
            })?;
        Ok(Self {
            tx,
            worker: Some(worker),
        })
    }

    fn append_async(&self, line: String) {
        let _ = self.tx.send(WriterMsg::Append(line));
    }

    fn flush(&self) -> io::Result<()> {
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        let _ = self.tx.send(WriterMsg::Flush(ack_tx));
        ack_rx
            .recv()
            .unwrap_or_else(|_| Err(io::Error::other("wal writer stopped")))
    }

    fn compact(&self) -> io::Result<()> {
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        let _ = self.tx.send(WriterMsg::Compact(ack_tx));
        ack_rx
            .recv()
            .unwrap_or_else(|_| Err(io::Error::other("wal writer stopped")))
    }
}

impl Drop for AsyncWalWriter {
    fn drop(&mut self) {
        let _ = self.tx.send(WriterMsg::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

/// Crash-proof wrapper around [`CommandHistory`] backed by a non-blocking on-disk WAL.
pub struct DurableCommandHistory {
    history: CommandHistory,
    writer: AsyncWalWriter,
    next_seq: u64,
}

impl DurableCommandHistory {
    /// Opens `wal_path`, recovers and replays any prior uncompacted records via `codec`,
    /// and starts the non-blocking background writer for future mutations.
    pub fn open_and_recover(
        wal_path: impl AsRef<Path>,
        max_depth: usize,
        codec: &dyn CommandCodec,
    ) -> Result<(Self, WalRecoveryReport), String> {
        let path = wal_path.as_ref().to_path_buf();
        let report =
            WalJournal::open_and_recover(&path).map_err(|e| format!("wal open failed: {e}"))?;
        let mut history = CommandHistory::new(max_depth);
        for rec in &report.records {
            match rec.op {
                JournalOp::Exec => {
                    let cmd = codec.decode(&rec.kind, &rec.payload)?;
                    history.execute(cmd);
                }
                JournalOp::Undo => {
                    history.undo();
                }
                JournalOp::Redo => {
                    history.redo();
                }
            }
        }
        let writer =
            AsyncWalWriter::spawn(path).map_err(|e| format!("wal writer spawn failed: {e}"))?;
        let next_seq = report.next_seq;
        Ok((
            Self {
                history,
                writer,
                next_seq,
            },
            report,
        ))
    }

    /// Executes `command`, pushes it onto the undo stack, and asynchronously persists it to the WAL.
    pub fn execute(&mut self, command: Box<dyn JournaledCommand>) {
        let line = format_record_line(
            self.next_seq,
            JournalOp::Exec,
            command.kind(),
            &command.encode_payload(),
        );
        self.next_seq += 1;
        self.history.execute(command);
        self.writer.append_async(line);
    }

    /// Undoes the most recent command and records the `UNDO` marker in the WAL.
    pub fn undo(&mut self) -> Option<String> {
        let label = self.history.undo()?;
        let line = format_record_line(self.next_seq, JournalOp::Undo, "", "");
        self.next_seq += 1;
        self.writer.append_async(line);
        Some(label)
    }

    /// Re-applies the most recently undone command and records the `REDO` marker in the WAL.
    pub fn redo(&mut self) -> Option<String> {
        let label = self.history.redo()?;
        let line = format_record_line(self.next_seq, JournalOp::Redo, "", "");
        self.next_seq += 1;
        self.writer.append_async(line);
        Some(label)
    }

    /// Waits for all queued WAL records to hit disk (`sync_data`).
    pub fn flush(&self) -> io::Result<()> {
        self.writer.flush()
    }

    /// Truncates the WAL after an explicit full-project checkpoint save.
    pub fn checkpoint_compact(&mut self) -> io::Result<()> {
        self.next_seq = 1;
        self.writer.compact()
    }

    #[must_use]
    pub fn inner(&self) -> &CommandHistory {
        &self.history
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct RenameCmd {
        target: Rc<RefCell<String>>,
        before: String,
        after: String,
    }

    impl UndoableCommand for RenameCmd {
        fn label(&self) -> &str {
            "Rename Symbol"
        }
        fn apply(&mut self) {
            *self.target.borrow_mut() = self.after.clone();
        }
        fn revert(&mut self) {
            *self.target.borrow_mut() = self.before.clone();
        }
    }

    impl JournaledCommand for RenameCmd {
        fn kind(&self) -> &'static str {
            "rename"
        }
        fn encode_payload(&self) -> String {
            format!("{}|{}", self.before, self.after)
        }
    }

    struct TestCodec {
        target: Rc<RefCell<String>>,
    }

    impl CommandCodec for TestCodec {
        fn decode(&self, kind: &str, payload: &str) -> Result<Box<dyn JournaledCommand>, String> {
            if kind != "rename" {
                return Err(format!("unknown kind: {kind}"));
            }
            let (before, after) = payload
                .split_once('|')
                .ok_or_else(|| "invalid payload".to_string())?;
            Ok(Box::new(RenameCmd {
                target: Rc::clone(&self.target),
                before: before.into(),
                after: after.into(),
            }))
        }
    }

    #[test]
    fn durable_wal_recovers_after_crash_and_torn_tail_write() {
        let dir = std::env::temp_dir().join(format!(
            "astra_wal_test_{}",
            std::process::id()
        ));
        let wal_path = dir.join("session.wal");
        let _ = std::fs::remove_dir_all(&dir);

        // Session 1: analyst performs two renames and one undo, then process dies abruptly.
        let sym1 = Rc::new(RefCell::new("FUN_00401000".to_string()));
        let codec1 = TestCodec { target: Rc::clone(&sym1) };
        {
            let (mut hist, _) = DurableCommandHistory::open_and_recover(&wal_path, 32, &codec1)
                .expect("open session 1");
            hist.execute(Box::new(RenameCmd {
                target: Rc::clone(&sym1),
                before: "FUN_00401000".into(),
                after: "parse_header".into(),
            }));
            hist.execute(Box::new(RenameCmd {
                target: Rc::clone(&sym1),
                before: "parse_header".into(),
                after: "decrypt_payload".into(),
            }));
            hist.undo();
            hist.flush().expect("flush wal");
            assert_eq!(*sym1.borrow(), "parse_header");
        }

        // Simulate a partial/corrupted torn write from a mid-write SIGKILL.
        let mut f = OpenOptions::new().append(true).open(&wal_path).expect("append corrupt");
        f.write_all(b"deadbeef|99|EXEC|rename|broken_partial").expect("write torn tail");
        drop(f);

        // Session 2: fresh state recovers exact analyst work & truncates torn tail.
        let sym2 = Rc::new(RefCell::new("FUN_00401000".to_string()));
        let codec2 = TestCodec { target: Rc::clone(&sym2) };
        let (mut hist2, report) =
            DurableCommandHistory::open_and_recover(&wal_path, 32, &codec2).expect("recover");
        assert_eq!(report.records.len(), 3);
        assert!(report.truncated_tail_bytes > 0);
        assert_eq!(*sym2.borrow(), "parse_header");
        assert!(hist2.inner().can_redo());

        // Redo still works seamlessly after crash recovery!
        hist2.redo();
        assert_eq!(*sym2.borrow(), "decrypt_payload");

        hist2.checkpoint_compact().expect("compact");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
