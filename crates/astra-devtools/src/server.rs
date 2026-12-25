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
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

type Request = (String, Sender<String>);

/// Handle to a running devtools listener.
pub struct DevtoolsServer {
    addr: SocketAddr,
    rx: Receiver<Request>,
}

impl DevtoolsServer {
    /// Starts listening on `127.0.0.1:port` (`0` picks a free port).
    ///
    /// The accept thread lives for the rest of the process; dropping the handle stops command
    /// execution but not the OS listener.
    pub fn bind_loopback(port: u16) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let addr = listener.local_addr()?;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let tx = tx.clone();
                thread::spawn(move || serve_connection(stream, &tx));
            }
        });
        Ok(Self { addr, rx })
    }

    #[must_use]
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Executes every queued command on this thread and replies; returns how many ran.
    pub fn poll(&self, handler: &mut impl AutomationHandler) -> usize {
        let mut handled = 0;
        while let Ok((line, reply)) = self.rx.try_recv() {
            let _ = reply.send(dispatch_automation_json(handler, &line));
            handled += 1;
        }
        handled
    }
}

fn serve_connection(stream: TcpStream, tx: &Sender<Request>) {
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
}
