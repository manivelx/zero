//! The part of MRX Desktop's IPC (protocol 3) that ZERO uses.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

fn request(command: serde_json::Value) -> Option<Result<(), String>> {
    let directory = std::env::var_os("XDG_RUNTIME_DIR")?;
    // No socket means MRX is not the running desktop.
    let mut stream = UnixStream::connect(std::path::Path::new(&directory).join("mrx.sock")).ok()?;
    let timeout = Some(Duration::from_secs(3));
    let envelope = serde_json::json!({"protocol_version": 3, "request_id": 1, "request": command});
    let answer = stream
        .set_read_timeout(timeout)
        .and_then(|()| stream.set_write_timeout(timeout))
        .and_then(|()| writeln!(stream, "{envelope}"))
        .and_then(|()| {
            let mut line = String::new();
            BufReader::new(stream.take(1 << 20)).read_line(&mut line)?;
            Ok(line)
        });
    Some(match answer {
        Ok(line) => match serde_json::from_str::<serde_json::Value>(&line) {
            Ok(reply) if reply["ok"] == true => Ok(()),
            Ok(reply) => Err(format!(
                "MRX: {}",
                reply["message"].as_str().unwrap_or("refused")
            )),
            Err(e) => Err(format!("MRX sent an unreadable reply: {e}")),
        },
        Err(e) => Err(format!("MRX: {e}")),
    })
}

/// `None` when MRX is not running.
pub fn switch_workspace(number: u8) -> Option<Result<(), String>> {
    request(serde_json::json!({"command": "switch_workspace", "id": number}))
}
