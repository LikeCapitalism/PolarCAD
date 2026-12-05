//! Upload files to the printer's storage over implicit FTPS (port 990).

use super::mqtt::tls_connect;
use rustls::{ClientConnection, StreamOwned};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

type Tls = StreamOwned<ClientConnection, TcpStream>;

struct Control {
    reader: BufReader<Tls>,
    host: String,
}

impl Control {
    fn reply(&mut self) -> Result<(u16, String), String> {
        let mut text = String::new();
        loop {
            let mut line = String::new();
            let n = self.reader.read_line(&mut line).map_err(|e| format!("FTP connection lost: {e}"))?;
            if n == 0 {
                return Err("The printer closed the FTP connection".into());
            }
            text.push_str(&line);
            // Multi-line replies end with "123 " (code then a space).
            let b = line.as_bytes();
            if b.len() >= 4 && b[..3].iter().all(u8::is_ascii_digit) && b[3] == b' ' {
                let code = line[..3].parse().unwrap_or(0);
                return Ok((code, text.trim_end().to_owned()));
            }
        }
    }

    fn cmd(&mut self, line: &str) -> Result<(u16, String), String> {
        let s = self.reader.get_mut();
        s.write_all(format!("{line}\r\n").as_bytes()).map_err(|e| format!("FTP connection lost: {e}"))?;
        s.flush().map_err(|e| format!("FTP connection lost: {e}"))?;
        self.reply()
    }

    fn expect(&mut self, line: &str, ok: &[u16]) -> Result<String, String> {
        let (code, text) = self.cmd(line)?;
        if ok.contains(&code) {
            Ok(text)
        } else {
            let shown = if line.starts_with("PASS") { "PASS ****" } else { line };
            Err(format!("Printer said \"{text}\" to {shown}"))
        }
    }
}

fn parse_pasv(text: &str) -> Option<u16> {
    let inner = &text[text.find('(')? + 1..text.find(')')?];
    let nums: Vec<u16> = inner.split(',').filter_map(|s| s.trim().parse().ok()).collect();
    (nums.len() == 6).then(|| nums[4] * 256 + nums[5])
}

/// Upload `data` as `remote_name` in the root of the printer's storage.
/// `progress` gets values from 0.0 to 1.0.
pub fn upload(
    host: &str,
    access_code: &str,
    remote_name: &str,
    data: &[u8],
    mut progress: impl FnMut(f32),
) -> Result<(), String> {
    let timeout = Duration::from_secs(15);
    let stream = tls_connect(host, 990, timeout)?;
    let mut ctl = Control { reader: BufReader::new(stream), host: host.to_owned() };
    let (code, text) = ctl.reply()?;
    if code != 220 {
        return Err(format!("Unexpected FTP greeting: {text}"));
    }
    ctl.expect("USER bblp", &[331, 230])?;
    ctl.expect(&format!("PASS {access_code}"), &[230])
        .map_err(|_| "The printer rejected the access code".to_string())?;
    ctl.expect("PBSZ 0", &[200])?;
    ctl.expect("PROT P", &[200])?;
    ctl.expect("TYPE I", &[200])?;
    let pasv = ctl.expect("PASV", &[227])?;
    // Always connect back to the printer's own address; some firmwares
    // report an internal one in the PASV reply.
    let port = parse_pasv(&pasv).ok_or("The printer sent an unreadable PASV reply")?;

    let mut data_conn = tls_connect_lazy(&ctl.host, port, timeout)?;
    let (code, text) = ctl.cmd(&format!("STOR {remote_name}"))?;
    if code != 150 && code != 125 {
        return Err(format!("The printer would not accept the file: {text}"));
    }
    // The TLS handshake on the data connection only starts after STOR.
    finish_handshake(&mut data_conn, &ctl.host)?;

    let total = data.len().max(1);
    let mut sent = 0;
    for chunk in data.chunks(64 * 1024) {
        data_conn.write_all(chunk).map_err(|e| format!("Upload interrupted: {e}"))?;
        sent += chunk.len();
        progress(sent as f32 / total as f32);
    }
    data_conn.flush().map_err(|e| format!("Upload interrupted: {e}"))?;
    data_conn.conn.send_close_notify();
    let _ = data_conn.flush();
    let _ = data_conn.sock.shutdown(std::net::Shutdown::Write);
    // Drain until the server closes its side.
    let mut sink = [0u8; 256];
    while matches!(data_conn.read(&mut sink), Ok(n) if n > 0) {}
    drop(data_conn);

    let (code, text) = ctl.reply()?;
    if code != 226 && code != 250 {
        return Err(format!("Upload failed: {text}"));
    }
    let _ = ctl.cmd("QUIT");
    Ok(())
}

fn tls_connect_lazy(host: &str, port: u16, timeout: Duration) -> Result<Tls, String> {
    let addr = super::mqtt::resolve(host, port)?;
    let tcp = TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("Could not open the data connection: {e}"))?;
    tcp.set_read_timeout(Some(timeout)).ok();
    tcp.set_write_timeout(Some(timeout)).ok();
    let conn = ClientConnection::new(super::tls::config(), super::tls::server_name(host)?)
        .map_err(|e| format!("TLS setup failed: {e}"))?;
    Ok(StreamOwned::new(conn, tcp))
}

fn finish_handshake(s: &mut Tls, host: &str) -> Result<(), String> {
    while s.conn.is_handshaking() {
        s.conn
            .complete_io(&mut s.sock)
            .map_err(|e| format!("Secure data connection to {host} failed: {e}"))?;
    }
    Ok(())
}


#[cfg(test)]
mod tests {
    #[test]
    fn reads_pasv_port() {
        assert_eq!(super::parse_pasv("227 Entering Passive Mode (192,168,1,5,195,80)."), Some(195 * 256 + 80));
    }
}
