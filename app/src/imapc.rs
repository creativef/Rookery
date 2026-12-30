//! Reading mail over IMAP without ever marking it read.
//!
//! curl can't hand back the body of a `BODY.PEEK[]` fetch (it drops IMAP
//! literals on custom requests), and its own fetch marks mail as read. So
//! reading talks IMAP itself, over Apple's TLS (Secure Transport, through
//! the security-framework crate the app already uses for the Keychain), with
//! the certificate and the host name checked as usual.
//!
//! Two locks keep mail unread: the inbox is opened with EXAMINE (read-only,
//! where a server may not set \Seen at all), and bodies are fetched with
//! BODY.PEEK[]. No STORE is ever sent. If the connection drops halfway,
//! nothing was changed, so there is nothing to put back.
//!
//! A plain (unencrypted) connection is allowed only to this Mac itself,
//! for the test servers.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

/// One answer: its lines (a literal shows inside its line as a quoted
/// string) and the literals' raw bytes, in order.
#[derive(Debug, Default)]
pub struct Answer {
    pub lines: Vec<String>,
    pub literals: Vec<Vec<u8>>,
}

pub struct Session {
    io: BufReader<Box<dyn Stream>>,
    next: u32,
}

const WAIT: Duration = Duration::from_secs(60);
/// The biggest message read: a bigger one is refused, not half-read.
const MOST_BYTES: usize = 40 * 1024 * 1024;

/// Where an address points: (host, port, encrypted).
pub fn place(url: &str) -> Result<(String, u16, bool), String> {
    let (tls, rest) = if let Some(r) = url.strip_prefix("imaps://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("imap://") {
        (false, r)
    } else {
        return Err("A mail address starts with imaps://.".into());
    };
    let hostport = rest.split('/').next().unwrap_or("");
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().map_err(|_| "That mail address has a bad port.".to_string())?),
        None => (hostport.to_string(), if tls { 993 } else { 143 }),
    };
    if host.is_empty() {
        return Err("That mail address has no server.".into());
    }
    if !tls && !matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]") {
        return Err("Mail is only read over an encrypted connection (imaps://).".into());
    }
    Ok((host, port, tls))
}

fn plain(e: std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => "It took too long to answer.".into(),
        std::io::ErrorKind::ConnectionRefused => "Nothing answered at that address.".into(),
        std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::BrokenPipe => "The mail server closed the connection partway. Nothing was changed.".into(),
        _ => format!("The mail server couldn't be reached ({e})."),
    }
}

impl Session {
    /// Connect and sign in.
    pub fn open(url: &str, user: &str, password: &str) -> Result<Session, String> {
        let (host, port, tls) = place(url)?;
        let addr = (host.trim_matches(|c| c == '[' || c == ']'), port).to_socket_addrs().map_err(|_| "That address can't be found. Is this Mac online?".to_string())?.next().ok_or("That address can't be found. Is this Mac online?")?;
        let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(20)).map_err(plain)?;
        tcp.set_read_timeout(Some(WAIT)).map_err(plain)?;
        tcp.set_write_timeout(Some(WAIT)).map_err(plain)?;
        let stream: Box<dyn Stream> = if tls { Box::new(secure(&host, tcp)?) } else { Box::new(tcp) };
        let mut s = Session { io: BufReader::new(stream), next: 1 };
        let mut greeting = String::new();
        s.io.read_line(&mut greeting).map_err(plain)?;
        if !greeting.starts_with("* OK") && !greeting.starts_with("* PREAUTH") {
            return Err("The mail server didn't say hello.".into());
        }
        let login = format!("LOGIN {} {}", quote(user)?, quote(password)?);
        s.run(&login).map_err(|e| if e.to_uppercase().contains("AUTH") || e.contains("Invalid") || e.contains("NO ") { "The address or password was turned down. For Gmail, use an app password, not your normal one.".to_string() } else { e })?;
        Ok(s)
    }

    /// Send one command and read its whole answer.
    pub fn run(&mut self, command: &str) -> Result<Answer, String> {
        if command.contains(['\r', '\n']) {
            return Err("That command had a line break in it.".into());
        }
        let tag = format!("R{:03}", self.next);
        self.next += 1;
        let out = self.io.get_mut();
        out.write_all(format!("{tag} {command}\r\n").as_bytes()).map_err(plain)?;
        out.flush().map_err(plain)?;
        let mut a = Answer::default();
        loop {
            let line = self.logical_line(&mut a.literals)?;
            if let Some(rest) = line.strip_prefix(&format!("{tag} ")) {
                if rest.starts_with("OK") {
                    return Ok(a);
                }
                return Err(rest.trim_start_matches("NO ").trim_start_matches("BAD ").to_string());
            }
            a.lines.push(line);
        }
    }

    /// One response line, with any literals ({n} then n bytes) read in.
    fn logical_line(&mut self, literals: &mut Vec<Vec<u8>>) -> Result<String, String> {
        let mut line = String::new();
        loop {
            let mut part = Vec::new();
            let n = self.io.read_until(b'\n', &mut part).map_err(plain)?;
            if n == 0 {
                return Err(plain(std::io::ErrorKind::UnexpectedEof.into()));
            }
            let part = String::from_utf8_lossy(&part).trim_end_matches(['\r', '\n']).to_string();
            let size = part.strip_suffix('}').and_then(|p| p.rsplit_once('{')).and_then(|(_, n)| n.parse::<usize>().ok());
            match size {
                Some(size) => {
                    if size > MOST_BYTES {
                        return Err("That message is too big to read here.".into());
                    }
                    let mut bytes = vec![0u8; size];
                    self.io.read_exact(&mut bytes).map_err(plain)?;
                    line.push_str(&part[..part.rfind('{').unwrap_or(part.len())]);
                    line.push_str(&quote_any(&String::from_utf8_lossy(&bytes)));
                    literals.push(bytes);
                }
                None => {
                    line.push_str(&part);
                    return Ok(line);
                }
            }
        }
    }

    pub fn logout(mut self) {
        let _ = self.run("LOGOUT");
    }
}

/// TLS with the usual checks: a trusted certificate, for this host.
fn secure(host: &str, tcp: TcpStream) -> Result<impl Stream, String> {
    use security_framework::secure_transport::{ClientBuilder, ClientHandshakeError};
    match ClientBuilder::new().handshake(host, tcp) {
        Ok(s) => Ok(s),
        Err(ClientHandshakeError::Failure(e)) => Err(format!("The mail server's certificate couldn't be trusted, so nothing was sent ({e}).")),
        Err(ClientHandshakeError::Interrupted(_)) => Err("The secure connection didn't finish.".into()),
    }
}

/// An IMAP quoted string; refuses what can't be sent that way.
pub fn quote(s: &str) -> Result<String, String> {
    if s.contains(['\r', '\n', '\0']) {
        return Err("That has a line break in it.".into());
    }
    Ok(quote_any(s))
}

fn quote_any(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace(['\r', '\n'], " "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mail_is_only_read_encrypted_except_on_this_mac() {
        assert_eq!(place("imaps://imap.gmail.com"), Ok(("imap.gmail.com".into(), 993, true)));
        assert_eq!(place("imap://127.0.0.1:1430"), Ok(("127.0.0.1".into(), 1430, false)));
        assert!(place("imap://imap.gmail.com").is_err());
        assert!(place("http://imap.gmail.com").is_err());
    }

    #[test]
    fn nothing_breaks_a_command_line() {
        assert!(quote("a\r\nR001 STORE 1 +FLAGS (\\Seen)").is_err());
        assert_eq!(quote("pa\"ss\\").unwrap(), "\"pa\\\"ss\\\\\"");
    }

    /// By hand only (it reaches the internet, no account, no password):
    /// Gmail's certificate is trusted, and a bad one is refused.
    #[test]
    #[ignore]
    fn real_certificates_are_checked() {
        let tcp = TcpStream::connect("imap.gmail.com:993").unwrap();
        assert!(secure("imap.gmail.com", tcp).is_ok());
        let tcp = TcpStream::connect("expired.badssl.com:443").unwrap();
        assert!(secure("expired.badssl.com", tcp).is_err());
        let tcp = TcpStream::connect("imap.gmail.com:993").unwrap();
        assert!(secure("not-gmail.example.com", tcp).is_err(), "the host name is checked too");
    }
}
