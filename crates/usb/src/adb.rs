//! Minimal blocking client for the `adb` server, which reaches Android phones over USB.

use std::io::{self, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

pub const DEFAULT_SERVER: SocketAddr =
    SocketAddr::new(std::net::IpAddr::V4(Ipv4Addr::LOCALHOST), 5037);
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phone {
    pub serial: String,
    /// False until the user allows this computer on the phone.
    pub allowed: bool,
}

fn open(server: SocketAddr) -> io::Result<TcpStream> {
    let stream = TcpStream::connect_timeout(&server, crate::DIAL_TIMEOUT)?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    Ok(stream)
}

/// Lengths are sent as four hexadecimal digits.
fn read_text(stream: &mut TcpStream) -> io::Result<String> {
    let mut length = [0; 4];
    stream.read_exact(&mut length)?;
    let length = std::str::from_utf8(&length)
        .ok()
        .and_then(|text| usize::from_str_radix(text, 16).ok())
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, "bad reply from adb"))?;
    let mut text = vec![0; length];
    stream.read_exact(&mut text)?;
    Ok(String::from_utf8_lossy(&text).into_owned())
}

fn request(stream: &mut TcpStream, text: &str) -> io::Result<()> {
    stream.write_all(format!("{:04x}{text}", text.len()).as_bytes())?;
    let mut answer = [0; 4];
    stream.read_exact(&mut answer)?;
    if &answer == b"OKAY" {
        return Ok(());
    }
    let reason = read_text(stream).unwrap_or_default();
    Err(io::Error::new(ErrorKind::ConnectionRefused, reason))
}

/// Lists Android phones, also those that do not allow this computer yet.
pub fn phones(server: SocketAddr) -> io::Result<Vec<Phone>> {
    let mut stream = open(server)?;
    request(&mut stream, "host:devices")?;
    let list = read_text(&mut stream)?;
    Ok(list
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(_, state)| matches!(*state, "device" | "unauthorized" | "authorizing"))
        .map(|(serial, state)| Phone {
            serial: serial.into(),
            allowed: state == "device",
        })
        .collect())
}

/// Connects to the socket with this name on the phone. Refused if no app has it open.
pub fn connect(server: SocketAddr, phone: &Phone, socket: &str) -> io::Result<TcpStream> {
    let mut stream = open(server)?;
    request(&mut stream, &format!("host:transport:{}", phone.serial))?;
    request(&mut stream, &format!("localabstract:{socket}"))?;
    Ok(stream)
}
