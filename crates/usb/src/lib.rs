//! Minimal blocking client for `usbmuxd`, the daemon that tunnels TCP to an iPhone over USB.
//! `adb` does the same for Android phones.

pub mod adb;

use plist::{Dictionary, Value};
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

pub const DEFAULT_SOCKET: &str = "/var/run/usbmuxd";
const MAX_REPLY: usize = 4 * 1024 * 1024;
const REPLY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: u64,
    pub udid: String,
}

fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

fn request(
    stream: &mut UnixStream,
    message: &str,
    extra: &[(&str, u64)],
) -> io::Result<Dictionary> {
    let mut d = Dictionary::new();
    d.insert("MessageType".into(), message.into());
    d.insert("ClientVersionString".into(), "pluglens".into());
    d.insert("ProgName".into(), "pluglens".into());
    d.insert("kLibUSBMuxVersion".into(), 3u64.into());
    for (key, value) in extra {
        d.insert((*key).into(), (*value).into());
    }
    let mut body = Vec::new();
    Value::Dictionary(d)
        .to_writer_xml(&mut body)
        .map_err(|e| invalid(e.to_string()))?;

    // Header: total length, protocol version 1, message type 8 (plist), tag. Little-endian.
    let mut out = Vec::with_capacity(16 + body.len());
    for field in [16 + body.len() as u32, 1, 8, 1] {
        out.extend_from_slice(&field.to_le_bytes());
    }
    out.extend_from_slice(&body);
    stream.write_all(&out)?;

    let mut header = [0u8; 16];
    stream.read_exact(&mut header)?;
    let len = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
    if !(16..=MAX_REPLY).contains(&len) {
        return Err(invalid(format!("bad usbmuxd reply length {len}")));
    }
    let mut body = vec![0; len - 16];
    stream.read_exact(&mut body)?;
    plist::from_bytes::<Dictionary>(&body).map_err(|e| invalid(e.to_string()))
}

fn open(socket: &Path) -> io::Result<UnixStream> {
    let stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(REPLY_TIMEOUT))?;
    Ok(stream)
}

/// Lists iPhones attached by USB cable (network-paired devices are skipped).
pub fn devices(socket: &Path) -> io::Result<Vec<Device>> {
    let reply = request(&mut open(socket)?, "ListDevices", &[])?;
    let list = reply
        .get("DeviceList")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("usbmuxd reply has no DeviceList"))?;
    Ok(list
        .iter()
        .filter_map(|entry| {
            let props = entry.as_dictionary()?.get("Properties")?.as_dictionary()?;
            if props.get("ConnectionType")?.as_string()? != "USB" {
                return None;
            }
            Some(Device {
                id: props.get("DeviceID")?.as_unsigned_integer()?,
                udid: props.get("SerialNumber")?.as_string()?.to_owned(),
            })
        })
        .collect())
}

/// Opens a TCP connection to `port` on the phone's loopback interface.
pub fn connect(socket: &Path, device: &Device, port: u16) -> io::Result<UnixStream> {
    let mut stream = open(socket)?;
    // usbmuxd expects the port in network byte order.
    let args = [
        ("DeviceID", device.id),
        ("PortNumber", u64::from(port.to_be())),
    ];
    let reply = request(&mut stream, "Connect", &args)?;
    match reply.get("Number").and_then(Value::as_unsigned_integer) {
        Some(0) => {
            stream.set_read_timeout(None)?;
            Ok(stream)
        }
        Some(2) => Err(io::Error::new(
            io::ErrorKind::NotFound,
            "iPhone was disconnected",
        )),
        Some(3) => Err(io::Error::new(
            io::ErrorKind::ConnectionRefused,
            "open PlugLens on the phone and tap Webcam or Share screen",
        )),
        other => Err(invalid(format!(
            "usbmuxd refused the connection: {other:?}"
        ))),
    }
}
