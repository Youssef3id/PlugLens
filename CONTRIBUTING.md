# Contributing

Bug reports and changes are welcome. For a bug, say which phone, phone system, Linux system and
graphics card you use, and add what `pluglens` prints in a terminal.

## Build it yourself

**PC** (needs [Rust](https://rustup.rs) and the GStreamer development packages):

```
sudo bash scripts/setup-system.sh   # video libraries and the virtual webcam
bash scripts/install-app.sh         # builds the app and adds it to the menu
cargo test --workspace
```

No phone at hand? `pluglens fake-phone 127.0.0.1:7801` acts as one, and
`pluglens --tcp 127.0.0.1:7801 --no-webcam` connects to it.

**Windows:** install Rust and both GStreamer packages (runtime and development, MSVC x86_64), set
`PKG_CONFIG_PATH` to its `lib\pkgconfig` and add its `bin` to `PATH`, then `cargo build`.
`packaging/windows.sh` makes the installer.

**Android** (needs the Android SDK and Java 17 or newer):

```
bash scripts/android.sh             # builds, and installs on the phone on the cable
cd android && ./gradlew testDebugUnitTest lintDebug
```

**iPhone** from Linux: set up [xtool](https://github.com/xtool-org/xtool) with its Swift toolchain,
then in `ios/`:

```
xtool dev run --usb
```

On a Mac: `brew install xcodegen`, `xcodegen generate` in `ios/`, open the project in Xcode and choose
your own team. With a free Apple ID, also change the bundle ID in `ios/project.yml` and the group in
`ios/Support/PlugLens.entitlements` (`group.` and the same ID).

## Send a change

Keep it small and about one thing. GitHub checks every pull request: format, lint and tests for the
PC, the Android app, and that the iPhone app builds. [`docs/DESIGN.md`](docs/DESIGN.md) explains how the
parts talk to each other; the phones and the PC must agree on `crates/protocol`.

By sending a change you agree that it is published under the GPL-3.0-or-later.
