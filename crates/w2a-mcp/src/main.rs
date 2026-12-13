//! Binaire `w2a-mcp` : serveur MCP sur stdio (un message JSON-RPC par ligne).
//!
//! stdout est réservé au protocole ; tout diagnostic part sur stderr.

use std::io::{self, BufRead, Write};

fn main() {
    let mut server = w2a_mcp::Server::new(w2a_core::engine());
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                eprintln!("w2a-mcp: lecture stdin impossible : {e}");
                break;
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = server.handle_line(&line) {
            if writeln!(stdout, "{reply}")
                .and_then(|_| stdout.flush())
                .is_err()
            {
                break;
            }
        }
    }
}
