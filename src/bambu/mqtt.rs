//! A very small MQTT 3.1.1 client: connect, subscribe, publish at QoS 0,
//! keep-alive pings. That is all a Bambu printer needs.

use super::tls;
use rustls::{ClientConnection, StreamOwned};
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

pub struct Mqtt {
    stream: StreamOwned<ClientConnection, TcpStream>,
    buf: Vec<u8>,
    next_packet_id: u16,
    last_sent: Instant,
}

pub struct Message {
    pub topic: String,
    pub payload: Vec<u8>,
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u16).to_be_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn packet(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![kind];
    let mut len = body.len();
    loop {
        let mut byte = (len % 128) as u8;
        len /= 128;
        if len > 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if len == 0 {
            break;
        }
    }
    out.extend_from_slice(body);
    out
}

pub fn resolve(host: &str, port: u16) -> Result<SocketAddr, String> {
    (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("Could not find {host}: {e}"))?
        .next()
        .ok_or_else(|| format!("Could not find {host}"))
}

pub fn tls_connect(host: &str, port: u16, timeout: Duration) -> Result<StreamOwned<ClientConnection, TcpStream>, String> {
    let addr = resolve(host, port)?;
    let tcp = TcpStream::connect_timeout(&addr, timeout).map_err(|e| match e.kind() {
        ErrorKind::TimedOut => format!("No answer from {host}. Is the printer on and on this network?"),
        ErrorKind::ConnectionRefused => format!("{host} refused the connection. Is LAN mode turned on?"),
        _ => format!("Could not reach {host}: {e}"),
    })?;
    tcp.set_read_timeout(Some(timeout)).ok();
    tcp.set_write_timeout(Some(timeout)).ok();
    tcp.set_nodelay(true).ok();
    let conn = ClientConnection::new(tls::config(), tls::server_name(host)?)
        .map_err(|e| format!("TLS setup failed: {e}"))?;
    let mut stream = StreamOwned::new(conn, tcp);
    // Finish the handshake now so errors show up here, not on first read.
    while stream.conn.is_handshaking() {
        stream
            .conn
            .complete_io(&mut stream.sock)
            .map_err(|e| format!("Secure connection to {host} failed: {e}"))?;
    }
    Ok(stream)
}

impl Mqtt {
    pub fn connect(host: &str, client_id: &str, user: &str, password: &str) -> Result<Self, String> {
        let stream = tls_connect(host, 8883, Duration::from_secs(6))?;
        let mut mqtt = Mqtt { stream, buf: Vec::new(), next_packet_id: 1, last_sent: Instant::now() };

        let mut body = Vec::new();
        put_str(&mut body, "MQTT");
        body.push(4); // protocol level 3.1.1
        body.push(0b1100_0010); // username, password, clean session
        body.extend_from_slice(&60u16.to_be_bytes());
        put_str(&mut body, client_id);
        put_str(&mut body, user);
        put_str(&mut body, password);
        mqtt.send(&packet(0x10, &body))?;

        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            if Instant::now() > deadline {
                return Err("The printer did not answer the login".into());
            }
            if let Some((kind, body)) = mqtt.read_packet()? {
                if kind >> 4 == 2 {
                    return match body.get(1).copied().unwrap_or(255) {
                        0 => {
                            mqtt.stream.sock.set_read_timeout(Some(Duration::from_millis(150))).ok();
                            Ok(mqtt)
                        }
                        4 | 5 => Err("The printer rejected the access code".into()),
                        code => Err(format!("The printer refused the connection (code {code})")),
                    };
                }
            }
        }
    }

    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.stream.write_all(bytes).map_err(|e| format!("Lost connection: {e}"))?;
        self.stream.flush().map_err(|e| format!("Lost connection: {e}"))?;
        self.last_sent = Instant::now();
        Ok(())
    }

    pub fn subscribe(&mut self, topic: &str) -> Result<(), String> {
        let mut body = Vec::new();
        body.extend_from_slice(&self.next_packet_id.to_be_bytes());
        self.next_packet_id = self.next_packet_id.wrapping_add(1).max(1);
        put_str(&mut body, topic);
        body.push(0);
        self.send(&packet(0x82, &body))
    }

    pub fn publish(&mut self, topic: &str, payload: &[u8]) -> Result<(), String> {
        let mut body = Vec::new();
        put_str(&mut body, topic);
        body.extend_from_slice(payload);
        self.send(&packet(0x30, &body))
    }

    /// Send a ping when the connection has been quiet for a while.
    pub fn keep_alive(&mut self) -> Result<(), String> {
        if self.last_sent.elapsed() > Duration::from_secs(30) {
            self.send(&[0xC0, 0x00])?;
        }
        Ok(())
    }

    /// Read whatever has arrived. Returns None when nothing complete is
    /// waiting, so callers can poll without blocking for long.
    pub fn poll(&mut self) -> Result<Option<Message>, String> {
        while let Some((kind, body)) = self.read_packet()? {
            if kind >> 4 == 3 {
                if body.len() < 2 {
                    continue;
                }
                let len = u16::from_be_bytes([body[0], body[1]]) as usize;
                let mut at = 2 + len;
                if at > body.len() {
                    continue;
                }
                let topic = String::from_utf8_lossy(&body[2..at]).into_owned();
                if (kind >> 1) & 0b11 > 0 {
                    at += 2; // packet id for QoS 1 and 2
                }
                return Ok(Some(Message { topic, payload: body.get(at..).unwrap_or_default().to_vec() }));
            }
        }
        Ok(None)
    }

    fn read_packet(&mut self) -> Result<Option<(u8, Vec<u8>)>, String> {
        loop {
            if let Some((kind, len, header)) = parse_header(&self.buf) {
                if self.buf.len() >= header + len {
                    let body = self.buf[header..header + len].to_vec();
                    self.buf.drain(..header + len);
                    return Ok(Some((kind, body)));
                }
            }
            let mut chunk = [0u8; 16 * 1024];
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err("The printer closed the connection".into()),
                Ok(n) => self.buf.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => return Ok(None),
                Err(e) => return Err(format!("Lost connection: {e}")),
            }
        }
    }

    pub fn disconnect(mut self) {
        let _ = self.send(&[0xE0, 0x00]);
        self.stream.conn.send_close_notify();
        let _ = self.stream.flush();
    }
}

fn parse_header(buf: &[u8]) -> Option<(u8, usize, usize)> {
    let kind = *buf.first()?;
    let mut len = 0usize;
    let mut mult = 1usize;
    for i in 1..5 {
        let b = *buf.get(i)?;
        len += (b & 0x7F) as usize * mult;
        if b & 0x80 == 0 {
            return Some((kind, len, i + 1));
        }
        mult *= 128;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remaining_length_roundtrip() {
        for len in [0usize, 1, 127, 128, 16_383, 16_384, 2_097_151] {
            let p = packet(0x30, &vec![0u8; len]);
            let (kind, parsed, header) = parse_header(&p).unwrap();
            assert_eq!(kind, 0x30);
            assert_eq!(parsed, len);
            assert_eq!(p.len(), header + len);
        }
    }
}
