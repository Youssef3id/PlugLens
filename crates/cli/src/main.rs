// Without this, Windows opens a black console window next to ours.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod gui;
mod settings;
mod style;
mod webcam;
mod wifi;

use pluglens_protocol::{DEVICE_PORT, Kind, Packet, SCREEN_PORT};
use pluglens_usb::{self as usb, adb, apple};
use std::error::Error;
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::process::Stdio;
use std::sync::Once;
use std::time::{Duration, Instant};
use webcam::Source;

/// The names that `android/app/src/main/kotlin/dev/pluglens/app/Link.kt` listens on.
const ANDROID_SCREEN: &str = "pluglens.screen";
const ANDROID_CAMERA: &str = "pluglens.camera";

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
  pluglens devices            list phones connected by USB
  pluglens probe              test the link to the app on the phone
  pluglens probe --tcp ADDR   same test over TCP (for fake-phone)
  pluglens fake-phone ADDR    act as the phone, for testing without one
  pluglens fake-phone ADDR --h264   same, as an old iPhone without HEVC
  pluglens fake-phone ADDR --screen same, sharing its screen with sound
  pluglens fake-phone ADDR --sound  same, sharing only its sound";

fn main() {
    #[cfg(windows)]
    windows::use_the_terminal();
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
        ["probe"] => connect_android().and_then(|android| match android {
            Some(stream) => probe(stream),
            None => connect_iphone().and_then(probe),
        }),
        ["probe", "--tcp", addr] => connect_tcp(addr).and_then(probe),
        ["fake-phone", addr] => webcam::fake_phone(addr, webcam::Codec::Hevc, Source::Camera),
        ["fake-phone", addr, "--h264"] => {
            webcam::fake_phone(addr, webcam::Codec::H264, Source::Camera)
        }
        ["fake-phone", addr, "--screen"] => {
            webcam::fake_phone(addr, webcam::Codec::Hevc, Source::Screen)
        }
        ["fake-phone", addr, "--sound"] => {
            webcam::fake_phone(addr, webcam::Codec::Hevc, Source::Sound)
        }
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };
    if let Err(e) = result {
        eprintln!("error: {}", explain(&*e));
        #[cfg(windows)]
        if args.is_empty() {
            windows::show_error(&explain(&*e));
        }
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

    /// Lets `pluglens devices` and the others print in the terminal they were started from.
    pub fn use_the_terminal() {
        // SAFETY: it has no conditions, and failing only means that there is no terminal.
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }

    /// For someone who opened the app from the menu and would see nothing at all.
    pub fn show_error(text: &str) {
        let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let title = windows_sys::w!("PlugLens");
        // SAFETY: both texts end with a zero and outlive the call.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title,
                MB_OK | MB_ICONERROR,
            )
        };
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

const NO_PHONE: &str = "no phone on the cable. Plug it in and unlock it, or connect by Wi-Fi.";

fn find_devices() -> Result<Vec<usb::Device>> {
    let found = usb::devices(usb::default_address());
    if found.as_ref().map_or(true, Vec::is_empty)
        && let Some(missing) = apple::missing(found.is_ok())
    {
        return Err(missing.into());
    }
    found.map_err(|e| match e.kind() {
        ErrorKind::NotFound | ErrorKind::ConnectionRefused => NO_PHONE.into(),
        // Windows only: nothing listens there.
        ErrorKind::TimedOut if cfg!(windows) => NO_PHONE.into(),
        _ => e.into(),
    })
}

fn list() -> Result<()> {
    // Each kind of phone needs its own service, and many people have only one of them.
    let mut missing = false;
    let iphones = find_devices().unwrap_or_else(|e| {
        missing = e.is::<apple::Missing>();
        if missing {
            println!("{e}. Get the driver: {}", apple::DRIVER_URL);
        }
        Vec::new()
    });
    let androids = find_androids();
    if iphones.is_empty() && androids.is_empty() && !missing {
        println!("no phone found");
    }
    for d in iphones {
        println!("iPhone {}", d.udid);
    }
    for p in androids {
        let state = if p.allowed {
            ""
        } else {
            " (USB debugging is not allowed yet)"
        };
        println!("Android {}{state}", p.serial);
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
    let iphone = match connect_iphone() {
        Ok(stream) => {
            return Ok(webcam::Link {
                writer: Box::new(stream.try_clone()?),
                reader: Box::new(stream),
            });
        }
        Err(e) => e,
    };
    let Some(stream) = connect_android()? else {
        return Err(iphone);
    };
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

fn find_androids() -> Vec<adb::Phone> {
    static STARTED: Once = Once::new();
    adb::phones(adb::DEFAULT_SERVER).unwrap_or_else(|_| {
        // Not everyone has it, and then there is nothing to say.
        STARTED.call_once(|| {
            let mut command = std::process::Command::new("adb");
            command.arg("start-server");
            command.stdout(Stdio::null()).stderr(Stdio::null());
            #[cfg(windows)]
            {
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                std::os::windows::process::CommandExt::creation_flags(
                    &mut command,
                    CREATE_NO_WINDOW,
                );
            }
            if let Ok(mut child) = command.spawn() {
                std::thread::spawn(move || child.wait());
            }
        });
        Vec::new()
    })
}

/// None if there is no Android phone on the cable.
fn connect_android() -> Result<Option<TcpStream>> {
    let phones = find_androids();
    let Some(phone) = phones.iter().find(|p| p.allowed).or(phones.first()) else {
        return Ok(None);
    };
    if !phone.allowed {
        return Err("look at the phone and allow USB debugging for this computer".into());
    }
    let connect = |name| adb::connect(adb::DEFAULT_SERVER, phone, name);
    let stream = connect(ANDROID_SCREEN)
        .or_else(|_| connect(ANDROID_CAMERA))
        .map_err(|e| match e.kind() {
            ErrorKind::ConnectionRefused => {
                "open PlugLens on the phone and tap Webcam or Share screen or sound".into()
            }
            _ => explain(&e),
        })?;
    stream.set_read_timeout(Some(READ_TIMEOUT))?;
    Ok(Some(stream))
}

fn connect_iphone() -> Result<usb::Stream> {
    let device = find_devices()?.into_iter().next().ok_or(NO_PHONE)?;
    let connect = |port| usb::connect(usb::default_address(), &device, port);
    // Closed unless the phone is sharing its screen, and then the camera is off.
    let stream = connect(SCREEN_PORT).or_else(|_| connect(DEVICE_PORT))?;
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
