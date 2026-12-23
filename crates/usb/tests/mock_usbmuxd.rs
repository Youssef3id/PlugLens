use pluglens_usb::{Device, connect, devices};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;

fn read_request(s: &mut UnixStream) -> plist::Dictionary {
    let mut h = [0u8; 16];
    s.read_exact(&mut h).unwrap();
    let mut body = vec![0; u32::from_le_bytes(h[..4].try_into().unwrap()) as usize - 16];
    s.read_exact(&mut body).unwrap();
    plist::from_bytes(&body).unwrap()
}

fn reply(s: &mut UnixStream, inner: &str) {
    let body =
        format!("<?xml version=\"1.0\"?><plist version=\"1.0\"><dict>{inner}</dict></plist>");
    for f in [16 + body.len() as u32, 1, 8, 1] {
        s.write_all(&f.to_le_bytes()).unwrap();
    }
    s.write_all(body.as_bytes()).unwrap();
}

/// Serves one connection with `inner`, then echoes 4 bytes if `echo`. Returns the request.
fn serve(
    name: &str,
    inner: &'static str,
    echo: bool,
) -> (PathBuf, std::thread::JoinHandle<plist::Dictionary>) {
    let path = std::env::temp_dir().join(format!("pluglens-{}-{name}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    let handle = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let req = read_request(&mut s);
        reply(&mut s, inner);
        if echo {
            let mut b = [0u8; 4];
            s.read_exact(&mut b).unwrap();
            s.write_all(&b).unwrap();
        }
        req
    });
    (path, handle)
}

#[test]
fn lists_only_usb_devices() {
    let (path, h) = serve(
        "list",
        "<key>DeviceList</key><array>\
         <dict><key>Properties</key><dict><key>ConnectionType</key><string>USB</string>\
         <key>DeviceID</key><integer>7</integer><key>SerialNumber</key><string>AAA</string></dict></dict>\
         <dict><key>Properties</key><dict><key>ConnectionType</key><string>Network</string>\
         <key>DeviceID</key><integer>8</integer><key>SerialNumber</key><string>BBB</string></dict></dict></array>",
        false,
    );
    assert_eq!(
        devices(&path).unwrap(),
        [Device {
            id: 7,
            udid: "AAA".into()
        }]
    );
    h.join().unwrap();
    std::fs::remove_file(path).unwrap();
}

#[test]
fn connect_sends_swapped_port_and_becomes_a_tunnel() {
    let (path, h) = serve("ok", "<key>Number</key><integer>0</integer>", true);
    let mut s = connect(
        &path,
        &Device {
            id: 7,
            udid: "AAA".into(),
        },
        7799,
    )
    .unwrap();
    s.write_all(b"ping").unwrap();
    let mut b = [0u8; 4];
    s.read_exact(&mut b).unwrap();
    assert_eq!(&b, b"ping");
    let req = h.join().unwrap();
    // 7799 = 0x1E77, byte-swapped = 0x771E
    assert_eq!(
        req.get("PortNumber").unwrap().as_unsigned_integer(),
        Some(0x771E)
    );
    assert_eq!(req.get("DeviceID").unwrap().as_unsigned_integer(), Some(7));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn closed_app_is_connection_refused() {
    let (path, h) = serve("refused", "<key>Number</key><integer>3</integer>", false);
    let err = connect(
        &path,
        &Device {
            id: 7,
            udid: "AAA".into(),
        },
        7799,
    )
    .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::ConnectionRefused);
    h.join().unwrap();
    std::fs::remove_file(path).unwrap();
}
