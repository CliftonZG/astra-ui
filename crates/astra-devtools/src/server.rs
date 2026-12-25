//! Loopback TCP server exposing the automation protocol to external tools (inspired by
//! `freya-devtools`).
//!
//! Wire format: one JSON [`AutomationCommand`](crate::AutomationCommand) per line in, one JSON
//! [`AutomationResponse`](crate::AutomationResponse) per line out. Connections are handled on
//! background threads, but commands are executed on the *caller's* thread inside
//! [`DevtoolsServer::poll`], so the UI state never needs to be `Send`.
//!
//! Security: binds `127.0.0.1` only and has no authentication, so any local process can drive the
//! app. Enable it explicitly in debug/dev builds only.

use crate::automation::{dispatch_automation_json, AutomationHandler};
use std::io::{self, BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;

type Request = (String, Sender<String>);
type Waker = Arc<dyn Fn() + Send + Sync + 'static>;

/// Handle to a running devtools listener.
pub struct DevtoolsServer {
    addr: SocketAddr,
    rx: Receiver<Request>,
    woken: Arc<AtomicBool>,
}

impl DevtoolsServer {
    /// Starts listening on `127.0.0.1:port` (`0` picks a free port).
    ///
    /// The accept thread lives for the rest of the process; dropping the handle stops command
    /// execution but not the OS listener.
    pub fn bind_loopback(port: u16) -> io::Result<Self> {
        Self::bind_loopback_inner(port, None)
    }

    /// Starts listening on `127.0.0.1:port` and invokes `waker` (coalesced across bursts) whenever
    /// an incoming loopback TCP line is queued, allowing a GUI event loop to stay at 0% idle CPU
    /// without polling timers.
    pub fn bind_loopback_with_waker(
        port: u16,
        waker: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        Self::bind_loopback_inner(port, Some(Arc::new(waker)))
    }

    fn bind_loopback_inner(port: u16, waker: Option<Waker>) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let addr = listener.local_addr()?;
        let (tx, rx) = mpsc::channel();
        let woken = Arc::new(AtomicBool::new(false));
        let accept_woken = Arc::clone(&woken);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let tx = tx.clone();
                let waker = waker.clone();
                let woken = Arc::clone(&accept_woken);
                thread::spawn(move || serve_connection(stream, &tx, waker.as_ref(), &woken));
            }
        });
        Ok(Self { addr, rx, woken })
    }

    #[must_use]
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Executes every queued command on this thread and replies; returns how many ran.
    pub fn poll(&self, handler: &mut impl AutomationHandler) -> usize {
        let mut handled = 0;
        loop {
            self.woken.store(false, Ordering::Release);
            let mut batch = 0;
            while let Ok((line, reply)) = self.rx.try_recv() {
                let _ = reply.send(dispatch_automation_json(handler, &line));
                batch += 1;
            }
            handled += batch;
            if batch == 0 {
                break;
            }
        }
        handled
    }
}

fn serve_connection(
    stream: TcpStream,
    tx: &Sender<Request>,
    waker: Option<&Waker>,
    woken: &AtomicBool,
) {
    let Ok(write_half) = stream.try_clone() else {
        return;
    };
    let (reply_tx, reply_rx) = mpsc::channel::<String>();
    thread::spawn(move || {
        let mut out = write_half;
        for line in reply_rx {
            if writeln!(out, "{line}").is_err() {
                break;
            }
        }
    });
    for line in BufReader::new(stream).lines().map_while(Result::ok) {
        if line.trim().is_empty() {
            continue;
        }
        if tx.send((line, reply_tx.clone())).is_err() {
            break;
        }
        if let Some(wake) = waker {
            if !woken.swap(true, Ordering::AcqRel) {
                wake();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::{AutomationCommand, AutomationResponse};
    use std::time::Duration;

    struct Echo(Vec<String>);
    impl AutomationHandler for Echo {
        fn handle_command(&mut self, cmd: AutomationCommand) -> AutomationResponse {
            if let AutomationCommand::ClickLabel { label } = cmd {
                self.0.push(label.clone());
                AutomationResponse::Ok {
                    message: format!("clicked {label}"),
                }
            } else {
                AutomationResponse::NotFound {
                    query: "other".into(),
                }
            }
        }
    }

    #[test]
    fn serves_json_lines_over_loopback_and_executes_on_polling_thread() {
        let server = DevtoolsServer::bind_loopback(0).expect("bind");
        assert!(server.addr().ip().is_loopback());

        let mut client = TcpStream::connect(server.addr()).expect("connect");
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("timeout");
        writeln!(client, r#"{{"cmd":"click_label","label":"Save"}}"#).expect("write");
        writeln!(client, "not json").expect("write");

        let mut host = Echo(Vec::new());
        let mut served = 0;
        for _ in 0..400 {
            served += server.poll(&mut host);
            if served >= 2 {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(served, 2);
        assert_eq!(host.0, vec!["Save"]);

        let mut reader = BufReader::new(client);
        let (mut a, mut b) = (String::new(), String::new());
        reader.read_line(&mut a).expect("reply 1");
        reader.read_line(&mut b).expect("reply 2");
        assert!(a.contains("clicked Save"), "{a}");
        assert!(b.contains(r#""status":"error""#), "{b}");
    }

    #[test]
    fn coalesced_waker_fires_on_incoming_line_and_rearms_after_poll() {
        use std::sync::atomic::AtomicUsize;

        let wakes = Arc::new(AtomicUsize::new(0));
        let wakes_cb = Arc::clone(&wakes);
        let server = DevtoolsServer::bind_loopback_with_waker(0, move || {
            wakes_cb.fetch_add(1, Ordering::SeqCst);
        })
        .expect("bind");

        let mut client = TcpStream::connect(server.addr()).expect("connect");
        client.set_read_timeout(Some(Duration::from_secs(5))).expect("timeout");
        writeln!(client, r#"{{"cmd":"click_label","label":"First"}}"#).expect("write 1");
        writeln!(client, r#"{{"cmd":"click_label","label":"Second"}}"#).expect("write 2");

        for _ in 0..400 {
            if wakes.load(Ordering::SeqCst) > 0 {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let first_wakes = wakes.load(Ordering::SeqCst);
        assert!(first_wakes >= 1, "waker must fire on incoming TCP line");

        let mut host = Echo(Vec::new());
        let mut served = 0;
        for _ in 0..400 {
            served += server.poll(&mut host);
            if served >= 2 {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(served, 2);

        // Sending another line after poll must re-trigger the waker.
        let before = wakes.load(Ordering::SeqCst);
        writeln!(client, r#"{{"cmd":"click_label","label":"Third"}}"#).expect("write 3");
        for _ in 0..400 {
            if wakes.load(Ordering::SeqCst) > before {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert!(wakes.load(Ordering::SeqCst) > before);
    }
}
