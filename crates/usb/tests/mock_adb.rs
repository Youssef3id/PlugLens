use pluglens_usb::adb::{Phone, connect, phones};
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener};

/// Expects these requests on one connection and answers each.
fn server(steps: Vec<(&'static str, &'static [u8])>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        for (request, answer) in steps {
            let mut got = vec![0; request.len()];
            stream.read_exact(&mut got).unwrap();
            assert_eq!(String::from_utf8_lossy(&got), request);
            stream.write_all(answer).unwrap();
        }
    });
    address
}

fn phone() -> Phone {
    Phone {
        serial: "ABC".into(),
        allowed: true,
    }
}

#[test]
fn lists_phones_and_tells_which_allow_this_computer() {
    let list = b"OKAY0028ABC\tdevice\nDEF\tunauthorized\nGHI\toffline\n";
    let found = phones(server(vec![("000chost:devices", list)])).unwrap();
    let found: Vec<_> = found.iter().map(|p| (&*p.serial, p.allowed)).collect();
    assert_eq!(found, [("ABC", true), ("DEF", false)]);
}

#[test]
fn connecting_becomes_a_tunnel() {
    let address = server(vec![
        ("0012host:transport:ABC", b"OKAY"),
        ("001dlocalabstract:pluglens.camera", b"OKAYhello"),
    ]);
    let mut stream = connect(address, &phone(), "pluglens.camera").unwrap();
    let mut hello = [0; 5];
    stream.read_exact(&mut hello).unwrap();
    assert_eq!(&hello, b"hello");
}

#[test]
fn a_closed_app_is_connection_refused() {
    let address = server(vec![
        ("0012host:transport:ABC", b"OKAY"),
        ("001dlocalabstract:pluglens.camera", b"FAIL0006closed"),
    ]);
    let error = connect(address, &phone(), "pluglens.camera").unwrap_err();
    assert_eq!(error.kind(), ErrorKind::ConnectionRefused);
}
