# PlugLens: use your phone as a webcam on Linux

Turn an **iPhone or Android phone into a webcam for Linux**, by USB cable or Wi-Fi, or mirror the
phone's screen and sound to the PC. A free, open source alternative to Camo and DroidCam for Ubuntu,
Debian, Fedora, Arch and openSUSE.

- Up to 4K at 60 fps, in any app that can use a webcam: Chrome, Firefox, Discord, OBS,
  and Zoom or Google Meet in the browser
- Live preview and full control from the PC: lens, zoom, focus, exposure, white balance,
  flashlight, stabilization, HDR, colour, flip and rotate
- The phone's screen and sound on the PC, or only its sound. **Mirror window** shows just the
  picture, to record in OBS
- Encrypted Wi-Fi, paired by scanning a QR code
- Private: the video goes straight from the phone to the PC, never through a server
- Free and open source, without accounts. The builds here have no ads; the App Store version, once it is
  out, will have one small ad on the start screen

> Early version. The iPhone app is tested on an iPhone 12 Pro Max, the PC app on CachyOS with an
> NVIDIA card. The Android app has only run in the emulator so far. Please
> [report](https://github.com/Youssef3id/PlugLens/issues) how it works on yours.

## Install

You need the PC app and the app for your phone. The PC app is for Linux; a first version for
Windows 10 and 11 is [being tested](#windows-early-version). There is no Mac version.

### 1. Linux PC

For Ubuntu, Debian, Arch, Fedora (with [RPM Fusion](https://rpmfusion.org/Configuration)),
openSUSE and systems based on them, on a 64-bit Intel or AMD PC:

```
curl -fsSL https://github.com/Youssef3id/PlugLens/releases/latest/download/install.sh | bash
```

It installs the app, the video libraries and the virtual webcam, and allows PlugLens through the
firewall on home networks. Restart the PC if it asks. Run it again to update.

### Windows (early version)

1. Install `PlugLens-Setup.exe` and open PlugLens. Windows may warn about an unknown publisher, because
   the installer is not signed.
2. **iPhone by cable:** Windows needs Apple's driver, which comes with
   [iTunes from Apple](https://www.apple.com/itunes/download/win64). PlugLens tells you if it is missing.
3. **As a webcam:** Windows has no PlugLens Camera yet. Install [OBS](https://obsproject.com), capture the
   window **PlugLens Mirror** and click *Start Virtual Camera*.

An Android phone connects by Wi-Fi; the cable works only if `adb` is installed. The iPhone app still has
to be installed from Linux or a Mac.

### 2a. Android phone (Android 10 or newer)

1. On the phone, open
   [PlugLens.apk](https://github.com/Youssef3id/PlugLens/releases/latest/download/PlugLens.apk).
2. Allow your browser to install apps when Android asks.
3. Open PlugLens. Wi-Fi works right away.

To use the **cable**, turn on USB debugging once: *Settings > About phone*, tap *Build number* seven
times, then *Settings > System > Developer options > USB debugging*. Plug the phone in and allow the PC.

### 2b. iPhone (iOS 15 or newer)

PlugLens is not in the App Store. You install it from the PC with your own Apple ID, as Apple allows
for developers. A free Apple ID is enough. Plug the iPhone in, unlock it, tap *Trust*, then run:

```
curl -fsSLO https://github.com/Youssef3id/PlugLens/releases/latest/download/iphone.sh
bash iphone.sh
```

It asks for your Apple ID and gives it to [xtool](https://github.com/xtool-org/xtool), the open source
program that signs the app with Apple. You can use a second Apple ID if you prefer. Then on the iPhone:

1. *Settings > General > VPN & Device Management*: tap your Apple ID, then **Trust**.
2. On iOS 16 or newer: *Settings > Privacy & Security > Developer Mode*: turn it on and restart.

With a free Apple ID the app stops after **7 days**: run `bash iphone.sh` again. Apple also allows
only 3 such apps on a phone. A paid developer account makes it a year.

## Connect

Open PlugLens on both. In your video app, choose **PlugLens Camera**.

- **Cable:** plug the phone in, unlock it and tap Trust (iPhone) or Allow (Android).
- **Wi-Fi:** click *Show QR code* on the PC and scan it with PlugLens on the phone.
- **OBS:** share the phone's screen, click *Open mirror window*, and capture the window
  **PlugLens Mirror**.

## Develop

| Folder | What it is |
|---|---|
| `crates/cli` | The PC app (Rust, GStreamer, egui) |
| `crates/protocol`, `crates/usb` | Packet format and USB connection |
| `ios` | The iPhone app (Swift) |
| `android` | The Android app (Kotlin) |
| `site` | Help and privacy policy pages |
| `docs/store/README.md` | App Store texts and steps |
| `docs/DESIGN.md` | How it works and why |
| `docs/RELEASE.md` | How to publish a new version |
| `CONTRIBUTING.md` | Build it yourself and send changes |
| `TASKS.md` | What is done and what is next |

```
cargo test --workspace
pluglens fake-phone 127.0.0.1:7801        # a simulated phone
pluglens fake-phone 127.0.0.1:7801 --h264 # the same, as an old iPhone without HEVC
pluglens --tcp 127.0.0.1:7801 --no-webcam # the app, without touching the webcam
```

## License

[GPL-3.0-or-later](LICENSE): use, change and share it freely. If you share a changed version, share its
source code under the same license.
