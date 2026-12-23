//! Wire format shared with the iPhone app (`ios/Sources/PlugLens/Wire.swift`).
//!
//! Every packet is a 20-byte big-endian header followed by the payload:
//! magic `IPCM` (4), version (1), kind (1), flags (2), timestamp in µs (8), length (4).

use std::io::{self, Read, Write};

pub const DEVICE_PORT: u16 = 7797;
/// Open only while the phone shares its screen.
pub const SCREEN_PORT: u16 = 7796;
pub const VERSION: u8 = 1;
pub const HEADER_LEN: usize = 20;
/// Upper bound on a payload, so a corrupt length cannot exhaust memory.
pub const MAX_PAYLOAD: usize = 16 * 1024 * 1024;
const MAGIC: [u8; 4] = *b"IPCM";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// Sent by the phone on connect; payload is UTF-8 text describing the device.
    Hello = 1,
    /// The phone answers with a `Pong` carrying the same payload and timestamp.
    Ping = 2,
    Pong = 3,
    /// The PC asks for video. The camera runs only until the connection closes.
    Start = 4,
    /// One HEVC or H.264 frame in Annex B form. Keyframes carry their parameter sets.
    Video = 5,
    /// UTF-8 text from the phone for the user, such as a missing camera permission.
    Notice = 6,
    /// JSON from the phone: limits of the current lens and live camera values.
    Info = 7,
    /// JSON from the PC: the complete camera settings.
    Control = 8,
    /// First packet over Wi-Fi: the secret token from the QR code.
    Auth = 9,
    /// The PC has received the video frame with this timestamp.
    Ack = 10,
    /// Sound of the shared screen: the sample rate (4 bytes, big-endian), then 16-bit
    /// little-endian samples. `flags` is the number of channels.
    /// Without a payload: the phone sends only sound now, no picture. It repeats this.
    Audio = 11,
}

/// Set in `flags` on a `Video` packet that can be decoded without earlier frames.
pub const FLAG_KEYFRAME: u16 = 1;

/// Set on `Hello` by a phone that wants an `Ack` per frame, and on `Start` by a PC that sends them.
pub const FLAG_ACKS: u16 = 1;

/// Set on `Hello` by an old phone that sends H.264, because it cannot compress HEVC.
pub const FLAG_H264: u16 = 2;

/// Set on `Hello` when the video is the phone's screen, not its camera.
pub const FLAG_SCREEN: u16 = 4;

/// Set on `Start` by a PC that can play `Audio`.
pub const FLAG_SOUND: u16 = 2;

/// Where the flags of a `Video` packet hold how many quarter turns clockwise make it upright.
pub const TURN_SHIFT: u16 = 4;

impl TryFrom<u8> for Kind {
    type Error = io::Error;
    fn try_from(v: u8) -> io::Result<Self> {
        Ok(match v {
            1 => Self::Hello,
            2 => Self::Ping,
            3 => Self::Pong,
            4 => Self::Start,
            5 => Self::Video,
            6 => Self::Notice,
            11 => Self::Audio,
            7 => Self::Info,
            8 => Self::Control,
            9 => Self::Auth,
            10 => Self::Ack,
            _ => return Err(invalid(format!("unknown packet kind {v}"))),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    pub kind: Kind,
    pub flags: u16,
    pub timestamp_us: u64,
    pub payload: Vec<u8>,
}

fn invalid(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

impl Packet {
    pub fn new(kind: Kind, timestamp_us: u64, payload: Vec<u8>) -> Self {
        Self {
            kind,
            flags: 0,
            timestamp_us,
            payload,
        }
    }

    pub fn write_to(&self, w: &mut impl Write) -> io::Result<()> {
        if self.payload.len() > MAX_PAYLOAD {
            return Err(invalid(format!(
                "payload too large: {}",
                self.payload.len()
            )));
        }
        let mut h = [0u8; HEADER_LEN];
        h[..4].copy_from_slice(&MAGIC);
        h[4] = VERSION;
        h[5] = self.kind as u8;
        h[6..8].copy_from_slice(&self.flags.to_be_bytes());
        h[8..16].copy_from_slice(&self.timestamp_us.to_be_bytes());
        h[16..].copy_from_slice(&(self.payload.len() as u32).to_be_bytes());
        w.write_all(&h)?;
        w.write_all(&self.payload)?;
        w.flush()
    }

    pub fn read_from(r: &mut impl Read) -> io::Result<Self> {
        let mut h = [0u8; HEADER_LEN];
        r.read_exact(&mut h)?;
        if h[..4] != MAGIC {
            return Err(invalid("bad magic: not an PlugLens stream".into()));
        }
        if h[4] != VERSION {
            return Err(invalid(format!(
                "protocol version {} (expected {VERSION})",
                h[4]
            )));
        }
        let kind = Kind::try_from(h[5])?;
        let len = u32::from_be_bytes(h[16..].try_into().unwrap()) as usize;
        if len > MAX_PAYLOAD {
            return Err(invalid(format!("payload too large: {len}")));
        }
        let mut payload = vec![0; len];
        r.read_exact(&mut payload)?;
        Ok(Self {
            kind,
            flags: u16::from_be_bytes([h[6], h[7]]),
            timestamp_us: u64::from_be_bytes(h[8..16].try_into().unwrap()),
            payload,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn golden() -> (Packet, Vec<u8>) {
        let mut p = Packet::new(Kind::Ping, 0x0102030405060708, b"abc".to_vec());
        p.flags = 0x0A0B;
        let bytes = b"IPCM\x01\x02\x0A\x0B\x01\x02\x03\x04\x05\x06\x07\x08\x00\x00\x00\x03abc";
        (p, bytes.to_vec())
    }

    #[test]
    fn matches_golden_bytes_both_ways() {
        let (p, bytes) = golden();
        let mut out = Vec::new();
        p.write_to(&mut out).unwrap();
        assert_eq!(out, bytes);
        assert_eq!(Packet::read_from(&mut bytes.as_slice()).unwrap(), p);
    }

    #[test]
    fn rejects_corrupt_headers() {
        for (offset, value) in [(0, b'X'), (4, 9), (5, 200), (16, 0xFF)] {
            let mut bytes = golden().1;
            bytes[offset] = value;
            let err = Packet::read_from(&mut bytes.as_slice()).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidData, "offset {offset}");
        }
    }

    #[test]
    fn truncated_packet_is_eof() {
        let bytes = golden().1;
        for n in 0..bytes.len() {
            let err = Packet::read_from(&mut &bytes[..n]).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
        }
    }
}
