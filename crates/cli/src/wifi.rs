//! Wi-Fi: the phone scans a QR code once and then calls this PC over an encrypted link.
//!
//! The code holds the SHA-256 of our certificate, so the phone knows this PC, and a secret
//! token, so we know the phone. Keep in step with `ios/Sources/PlugLens/Pairing.swift`.

use crate::Result;
use crate::webcam::Link;
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as BASE64;
use pluglens_protocol::{Kind, Packet};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection};
use serde::{Deserialize, Serialize};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

pub const PORT: u16 = 7798;
/// Strangers can open connections, so only a few may be unproven at once.
const MAX_UNPROVEN: usize = 4;
const PROOF_TIMEOUT: Duration = Duration::from_secs(4);

/// Secrets of this PC. Making new ones locks out every phone that scanned the old code.
#[derive(Clone, Serialize, Deserialize)]
struct Identity {
    certificate: String,
    key: String,
    token: String,
}

impl Identity {
    fn new() -> Result<Self> {
        let made = rcgen::generate_simple_self_signed(["pluglens".to_owned()])?;
        let mut token = [0u8; 32];
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut token)
            .map_err(|_| "no random numbers")?;
        Ok(Self {
            certificate: BASE64.encode(made.cert.der()),
            key: BASE64.encode(made.signing_key.serialize_der()),
            token: BASE64.encode(token),
        })
    }

    fn save(&self, path: &Path) -> Result<()> {
        std::fs::create_dir_all(path.parent().ok_or("no folder")?)?;
        let temporary = path.with_extension("tmp");
        let _ = std::fs::remove_file(&temporary);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        // On Windows the folder already keeps other people out.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&temporary)?;
        file.write_all(&serde_json::to_vec(self)?)?;
        std::fs::rename(temporary, path)?;
        Ok(())
    }

    fn server(&self) -> Result<Arc<ServerConfig>> {
        let certificate = CertificateDer::from(BASE64.decode(&self.certificate)?);
        let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(BASE64.decode(&self.key)?));
        let provider = Arc::new(provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_no_client_auth()
            .with_single_cert(vec![certificate], key)?;
        Ok(Arc::new(config))
    }

    fn code(&self, host: Ipv4Addr, port: u16) -> Result<String> {
        let certificate = BASE64.decode(&self.certificate)?;
        let hash = ring::digest::digest(&ring::digest::SHA256, &certificate);
        let name = if cfg!(windows) {
            std::env::var("COMPUTERNAME").unwrap_or_default()
        } else {
            std::fs::read_to_string("/etc/hostname").unwrap_or_default()
        };
        let name: String = name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .take(30)
            .collect();
        let (token, hash) = (&self.token, BASE64.encode(hash));
        Ok(format!(
            "pluglens://pair?h={host}&p={port}&t={token}&f={hash}&n={name}"
        ))
    }
}

/// The library warns that this one cannot resist future quantum computers. That does not matter
/// for live video on a home network, and it needs no C build tools.
#[allow(deprecated)]
fn provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

pub struct Wifi {
    enabled: AtomicBool,
    identity: Mutex<Identity>,
    path: PathBuf,
    /// The newest phone that proved itself and is not streaming yet.
    waiting: Mutex<Option<Link>>,
    unproven: AtomicUsize,
    problem: Mutex<Option<String>>,
}

impl Wifi {
    /// `path` is where the secrets are kept.
    pub fn new(path: PathBuf) -> Result<Arc<Self>> {
        let saved = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Identity>(&bytes).ok())
            .filter(|identity| identity.server().is_ok());
        let identity = match saved {
            Some(identity) => identity,
            None => {
                let identity = Identity::new()?;
                identity.save(&path)?;
                identity
            }
        };
        Ok(Arc::new(Self {
            enabled: AtomicBool::new(false),
            identity: Mutex::new(identity),
            path,
            waiting: Mutex::default(),
            unproven: AtomicUsize::new(0),
            problem: Mutex::default(),
        }))
    }

    /// The port is open only while this is on.
    pub fn enable(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
        if !on {
            self.waiting.lock().unwrap().take();
        }
    }

    pub fn problem(&self) -> Option<String> {
        self.problem.lock().unwrap().clone()
    }

    pub fn take(&self) -> Option<Link> {
        self.waiting.lock().unwrap().take()
    }

    /// The text of the QR code, for the network this PC is on now.
    pub fn code(&self) -> Result<String> {
        self.identity.lock().unwrap().code(own_address()?, PORT)
    }

    /// Makes a new code; phones that scanned the old one must scan again.
    pub fn renew(&self) -> Result<()> {
        let identity = Identity::new()?;
        identity.save(&self.path)?;
        *self.identity.lock().unwrap() = identity;
        self.waiting.lock().unwrap().take();
        Ok(())
    }

    pub fn serve(self: Arc<Self>) {
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(200));
                if !self.enabled.load(Ordering::Relaxed) {
                    continue;
                }
                let result = TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT))
                    .and_then(|listener| self.listen(&listener));
                *self.problem.lock().unwrap() = result.err().map(|e| format!("Wi-Fi: {e}"));
            }
        });
    }

    fn listen(self: &Arc<Self>, listener: &TcpListener) -> io::Result<()> {
        listener.set_nonblocking(true)?;
        *self.problem.lock().unwrap() = None;
        while self.enabled.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((socket, _)) => {
                    if self.unproven.fetch_add(1, Ordering::Relaxed) >= MAX_UNPROVEN {
                        self.unproven.fetch_sub(1, Ordering::Relaxed);
                        continue;
                    }
                    let wifi = self.clone();
                    std::thread::spawn(move || {
                        // A stranger or a broken connection: nothing to tell the user.
                        if let Ok(link) = wifi.prove(socket) {
                            *wifi.waiting.lock().unwrap() = Some(link);
                        }
                        wifi.unproven.fetch_sub(1, Ordering::Relaxed);
                    });
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Returns a link only if the other side knows the secret token.
    fn prove(&self, mut socket: TcpStream) -> Result<Link> {
        socket.set_nonblocking(false)?;
        socket.set_nodelay(true)?;
        socket.set_read_timeout(Some(PROOF_TIMEOUT))?;
        socket.set_write_timeout(Some(PROOF_TIMEOUT))?;
        let identity = self.identity.lock().unwrap().clone();
        let mut tls = ServerConnection::new(identity.server()?)?;
        while tls.is_handshaking() {
            tls.complete_io(&mut socket)?;
        }
        let tls = Arc::new(Mutex::new(tls));
        let mut reader = Reader {
            tls: tls.clone(),
            socket: socket.try_clone()?,
            raw: vec![0; 64 * 1024],
            unread: 0..0,
        };
        let first = Packet::read_from(&mut reader)?;
        let token = BASE64.decode(&identity.token)?;
        if first.kind != Kind::Auth || !same(&first.payload, &token) {
            return Err("wrong token".into());
        }
        Ok(Link {
            reader: Box::new(reader),
            writer: Box::new(Writer { tls, socket }),
        })
    }
}

/// Compares without revealing, through timing, how much was right.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |all, (x, y)| all | (x ^ y)) == 0
}

/// The address other devices use for this PC. Nothing is sent; this only asks for the route.
fn own_address() -> Result<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket
        .connect((Ipv4Addr::new(192, 0, 2, 1), 9))
        .map_err(|_| "this PC is not connected to a network")?;
    match socket.local_addr()?.ip() {
        std::net::IpAddr::V4(ip) => Ok(ip),
        std::net::IpAddr::V6(_) => Err("this network has no IPv4".into()),
    }
}

/// The two halves share the encryption state but never hold it while waiting for the network,
/// so a command can go out while the reader waits for video.
struct Reader {
    tls: Arc<Mutex<ServerConnection>>,
    socket: TcpStream,
    raw: Vec<u8>,
    /// The part of `raw` that is not decrypted yet.
    unread: std::ops::Range<usize>,
}

struct Writer {
    tls: Arc<Mutex<ServerConnection>>,
    socket: TcpStream,
}

fn send(tls: &mut MutexGuard<'_, ServerConnection>, socket: &mut TcpStream) -> io::Result<()> {
    while tls.wants_write() {
        tls.write_tls(socket)?;
    }
    Ok(())
}

impl Read for Reader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            {
                let mut tls = self.tls.lock().unwrap();
                match tls.reader().read(buffer) {
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                    other => return other,
                }
                if !self.unread.is_empty() {
                    let mut raw = &self.raw[self.unread.clone()];
                    self.unread.start += tls.read_tls(&mut raw)?;
                    tls.process_new_packets()
                        .map_err(|e| io::Error::new(ErrorKind::InvalidData, e))?;
                    send(&mut tls, &mut self.socket)?;
                    continue;
                }
            }
            let n = self.socket.read(&mut self.raw)?;
            if n == 0 {
                return Ok(0);
            }
            self.unread = 0..n;
        }
    }
}

impl Write for Writer {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let mut tls = self.tls.lock().unwrap();
        let n = tls.writer().write(buffer)?;
        send(&mut tls, &mut self.socket)?;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use rustls::pki_types::{ServerName, UnixTime};
    use rustls::{
        ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned,
    };

    /// Checks the certificate the way the iPhone app does.
    #[derive(Debug)]
    struct Pinned(Vec<u8>);

    impl ServerCertVerifier for Pinned {
        fn verify_server_cert(
            &self,
            certificate: &CertificateDer<'_>,
            _: &[CertificateDer<'_>],
            _: &ServerName<'_>,
            _: &[u8],
            _: UnixTime,
        ) -> std::result::Result<ServerCertVerified, rustls::Error> {
            let hash = ring::digest::digest(&ring::digest::SHA256, certificate);
            if hash.as_ref() == self.0 {
                Ok(ServerCertVerified::assertion())
            } else {
                Err(rustls::Error::General("another PC".into()))
            }
        }
        fn verify_tls12_signature(
            &self,
            _: &[u8],
            _: &CertificateDer<'_>,
            _: &DigitallySignedStruct,
        ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
            unreachable!("only TLS 1.3 is allowed")
        }
        fn verify_tls13_signature(
            &self,
            message: &[u8],
            certificate: &CertificateDer<'_>,
            signature: &DigitallySignedStruct,
        ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
            let known = provider().signature_verification_algorithms;
            rustls::crypto::verify_tls13_signature(message, certificate, signature, &known)
        }
        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            provider()
                .signature_verification_algorithms
                .supported_schemes()
        }
    }

    type Phone = StreamOwned<ClientConnection, TcpStream>;

    fn phone(port: u16, fingerprint: Vec<u8>) -> Phone {
        let provider = Arc::new(provider());
        let config = ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Pinned(fingerprint)))
            .with_no_client_auth();
        let name = ServerName::try_from("pluglens").unwrap();
        let tls = ClientConnection::new(Arc::new(config), name).unwrap();
        StreamOwned::new(tls, TcpStream::connect(("127.0.0.1", port)).unwrap())
    }

    fn part(code: &str, key: &str) -> Vec<u8> {
        let start = code.find(&format!("{key}=")).unwrap() + key.len() + 1;
        let value = code[start..].split('&').next().unwrap();
        BASE64.decode(value).unwrap()
    }

    /// A PC on a free port, with the text of its code.
    fn computer(name: &str) -> (Arc<Wifi>, u16, String) {
        let file = format!("pluglens-{}-{name}.json", std::process::id());
        let path = std::env::temp_dir().join(file);
        let wifi = Wifi::new(path.clone()).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let code = wifi
            .identity
            .lock()
            .unwrap()
            .code(Ipv4Addr::LOCALHOST, port)
            .unwrap();
        // Loading the saved file again must give the same code.
        let again = Wifi::new(path.clone()).unwrap();
        let same = again
            .identity
            .lock()
            .unwrap()
            .code(Ipv4Addr::LOCALHOST, port)
            .unwrap();
        assert_eq!(code, same);
        std::fs::remove_file(path).unwrap();
        wifi.enable(true);
        let server = wifi.clone();
        std::thread::spawn(move || server.listen(&listener));
        (wifi, port, code)
    }

    fn wait(wifi: &Wifi) -> Option<Link> {
        (0..100).find_map(|_| {
            std::thread::sleep(Duration::from_millis(20));
            wifi.take()
        })
    }

    #[test]
    fn a_phone_with_the_code_can_send_video_while_the_pc_sends_commands() {
        let (wifi, port, code) = computer("good");
        let mut phone = phone(port, part(&code, "f"));
        Packet::new(Kind::Auth, 0, part(&code, "t"))
            .write_to(&mut phone)
            .unwrap();
        let mut link = wait(&wifi).expect("the phone was let in");

        let video: Vec<u8> = (0..3_000_000).map(|i| (i % 251) as u8).collect();
        let expected = video.clone();
        let sender = std::thread::spawn(move || {
            for i in 0..20 {
                Packet::new(Kind::Video, i, video.clone())
                    .write_to(&mut phone)
                    .unwrap();
            }
            for i in 0..50 {
                assert_eq!(Packet::read_from(&mut phone).unwrap().timestamp_us, i);
            }
        });
        let mut writer = link.writer;
        let commands = std::thread::spawn(move || {
            for i in 0..50 {
                Packet::new(Kind::Control, i, vec![7; 400])
                    .write_to(&mut writer)
                    .unwrap();
            }
            writer
        });
        for i in 0..20 {
            let p = Packet::read_from(&mut link.reader).unwrap();
            assert_eq!((p.timestamp_us, p.payload == expected), (i, true));
        }
        let _writer = commands.join().unwrap();
        sender.join().unwrap();
    }

    #[test]
    fn strangers_are_kept_out() {
        let (wifi, port, code) = computer("bad");
        // Right PC, wrong token.
        let mut stranger = phone(port, part(&code, "f"));
        Packet::new(Kind::Auth, 0, vec![0; 32])
            .write_to(&mut stranger)
            .unwrap();
        assert!(Packet::read_from(&mut stranger).is_err());
        // Skipping the token.
        let mut stranger = phone(port, part(&code, "f"));
        Packet::new(Kind::Hello, 0, vec![])
            .write_to(&mut stranger)
            .unwrap();
        assert!(Packet::read_from(&mut stranger).is_err());
        assert!(wifi.take().is_none());
        // The phone refuses a PC with another certificate.
        let mut fooled = phone(port, vec![1; 32]);
        let sent = Packet::new(Kind::Auth, 0, part(&code, "t")).write_to(&mut fooled);
        assert!(sent.is_err());
        // An old code stops working once a new one is made.
        wifi.renew().unwrap();
        let mut old = phone(port, part(&code, "f"));
        assert!(
            Packet::new(Kind::Auth, 0, part(&code, "t"))
                .write_to(&mut old)
                .is_err()
        );
        assert!(wifi.take().is_none());
        std::fs::remove_file(&wifi.path).unwrap();
    }
}
