mod gui;
mod settings;
mod style;
mod webcam;
mod wifi;

use pluglens_protocol::{DEVICE_PORT, Kind, Packet};
use pluglens_usb as usb;
use std::error::Error;
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::{Duration, Instant};

/// Longer than any gap in a healthy stream; reaching it means iOS paused the app.
const READ_TIMEOUT: Duration = Duration::from_secs(4);

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const USAGE: &str = "usage:
  pluglens                    open the window: webcam, preview and controls
  pluglens --tcp ADDR         same, over TCP (for fake-phone)
  pluglens --tcp ADDR --no-webcam   same, without touching the webcam
  pluglens --wifi              open the window with the QR code for Wi-Fi
  pluglens start              webcam only, without a window
  pluglens start --tcp ADDR   same, over TCP (for fake-phone)
  pluglens devices            list iPhones connected by USB
  pluglens probe              test the link to the app on the iPhone
  pluglens probe --tcp ADDR   same test over TCP (for fake-phone)
  pluglens fake-phone ADDR    act as the phone, for testing without one
  pluglens fake-phone ADDR --h264   same, as an old iPhone without HEVC";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        [] => wifi().and_then(|wifi| {
            let source = wifi.clone();
            gui::run(move || any_link(&source), Some(wifi), false, false)
        }),
        ["--wifi", ref rest @ ..] if matches!(rest, [] | ["--no-webcam"]) => {
            let testing = !rest.is_empty();
            wifi().and_then(|wifi| {
                let source = wifi.clone();
                let connect = move || match source.take() {
                    Some(link) => Ok(link),
                    None if testing => Err("Waiting for a phone on Wi-Fi".into()),
                    None => usb_link(),
                };
                gui::run(connect, Some(wifi), true, testing)
            })
        }
        ["--tcp", addr, ref rest @ ..] if matches!(rest, [] | ["--no-webcam"]) => {
            let addr = addr.to_owned();
            gui::run(move || tcp_link(&addr), None, false, !rest.is_empty())
        }
        ["start"] => wifi().and_then(|wifi| {
            wifi.enable(settings::Store::load().wifi);
            webcam::run(|| any_link(&wifi), &saved_settings())
        }),
        ["start", "--tcp", addr, ref rest @ ..] if matches!(rest, [] | ["--no-webcam"]) => {
            let shared = saved_settings();
            shared.lock().no_webcam = !rest.is_empty();
            webcam::run(|| tcp_link(addr), &shared)
        }
        ["devices"] => list(),
        ["probe"] => connect_usb().and_then(probe),
        ["probe", "--tcp", addr] => connect_tcp(addr).and_then(probe),
        ["fake-phone", addr] => webcam::fake_phone(addr, webcam::Codec::Hevc),
        ["fake-phone", addr, "--h264"] => webcam::fake_phone(addr, webcam::Codec::H264),
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };
    if let Err(e) = result {
        eprintln!("error: {}", explain(&*e));
        std::process::exit(1);
    }
}

fn explain(e: &(dyn Error + 'static)) -> String {
    match e.downcast_ref::<std::io::Error>().map(|e| e.kind()) {
        Some(ErrorKind::WouldBlock | ErrorKind::TimedOut) => "the PlugLens app stopped answering. \
             iOS pauses it when the phone locks or another app is open."
            .into(),
        Some(ErrorKind::UnexpectedEof) => "the PlugLens app closed the connection".into(),
        _ => e.to_string(),
    }
}

fn find_devices() -> Result<Vec<usb::Device>> {
    usb::devices(Path::new(usb::DEFAULT_SOCKET)).map_err(|e| match e.kind() {
        ErrorKind::NotFound | ErrorKind::ConnectionRefused => {
            "no iPhone on the cable. Plug it in and unlock it, or connect by Wi-Fi.".into()
        }
        _ => e.into(),
    })
}

fn list() -> Result<()> {
    let devices = find_devices()?;
    if devices.is_empty() {
        println!("no iPhone found");
    }
    for d in devices {
        println!("{}", d.udid);
    }
    Ok(())
}

fn saved_settings() -> std::sync::Arc<webcam::Shared> {
    webcam::Shared::new(settings::Store::load().current)
}

fn wifi() -> Result<std::sync::Arc<wifi::Wifi>> {
    let wifi = wifi::Wifi::new(settings::Store::identity_path()?)?;
    wifi.clone().serve();
    Ok(wifi)
}

/// A phone that called over Wi-Fi, or else one on the cable.
fn any_link(wifi: &wifi::Wifi) -> Result<webcam::Link> {
    wifi.take().map_or_else(usb_link, Ok)
}

fn usb_link() -> Result<webcam::Link> {
    let stream = connect_usb()?;
    Ok(webcam::Link {
        writer: Box::new(stream.try_clone()?),
        reader: Box::new(stream),
    })
}

fn tcp_link(addr: &str) -> Result<webcam::Link> {
    let stream = connect_tcp(addr)?;
    Ok(webcam::Link {
        writer: Box::new(stream.try_clone()?),
        reader: Box::new(stream),
    })
}

fn connect_usb() -> Result<std::os::unix::net::UnixStream> {
    let device = find_devices()?
        .into_iter()
        .next()
        .ok_or("no iPhone found. Plug it in, unlock it and tap Trust.")?;
    let stream = usb::connect(Path::new(usb::DEFAULT_SOCKET), &device, DEVICE_PORT)?;
    stream.set_read_timeout(Some(READ_TIMEOUT))?;
    Ok(stream)
}

fn connect_tcp(addr: &str) -> Result<TcpStream> {
    let stream = TcpStream::connect(addr)?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(READ_TIMEOUT))?;
    Ok(stream)
}

fn echo(s: &mut (impl Read + Write), id: u64, payload: &[u8]) -> Result<Duration> {
    let start = Instant::now();
    Packet::new(Kind::Ping, id, payload.to_vec()).write_to(s)?;
    let pong = Packet::read_from(s)?;
    let elapsed = start.elapsed();
    if pong.kind != Kind::Pong || pong.timestamp_us != id || pong.payload != payload {
        return Err(format!("echo {id} came back wrong").into());
    }
    Ok(elapsed)
}

fn probe(mut s: impl Read + Write) -> Result<()> {
    let hello = Packet::read_from(&mut s)?;
    if hello.kind != Kind::Hello {
        return Err("the app did not say hello".into());
    }
    println!("connected: {}", String::from_utf8_lossy(&hello.payload));

    let mut rtt = Vec::new();
    for id in 0..200 {
        rtt.push(echo(&mut s, id, &[0x5A; 64])?);
    }
    rtt.sort();
    println!("round trip: median {:.2?}, p99 {:.2?}", rtt[100], rtt[197]);

    // Send-then-receive, so this is the average one-way rate.
    let chunk: Vec<u8> = (0..1024 * 1024).map(|i| (i * 31 % 251) as u8).collect();
    let mut total = Duration::ZERO;
    for id in 0..32 {
        total += echo(&mut s, 1000 + id, &chunk)?;
    }
    let mbit = (2 * 32 * chunk.len() * 8) as f64 / total.as_secs_f64() / 1e6;
    println!("throughput: {mbit:.0} Mbit/s (4K60 needs about 100)");
    println!("OK");
    Ok(())
}
