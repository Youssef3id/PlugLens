# PlugLens

Use an iPhone as a high-quality webcam on Linux, by USB cable or Wi-Fi.

- Up to 4K at 60 fps, in any app that can use a webcam: Chrome, Firefox, Discord, OBS
- Live preview and full control from the PC: lens, zoom, focus, exposure, white balance,
  flashlight, stabilization, HDR, colour, flip and rotate
- Encrypted Wi-Fi, paired by scanning a QR code
- Private: the video goes straight from the phone to the PC, never through a server

> Early version. It is tested on an iPhone 12 Pro Max with CachyOS and an NVIDIA card.

## Install on Linux

```
sudo bash scripts/setup-system.sh   # video libraries and the virtual webcam
bash scripts/install-app.sh         # the app and its menu icon
```

Then open **PlugLens** from the app menu. In your video app, choose **PlugLens Camera**.

## Install on the iPhone

The app is not in the App Store yet. It can be built and installed from Linux with
[xtool](https://github.com/xtool-org/xtool) and an Apple ID:

```
bash scripts/xtool.sh dev run --usb
```

Close PlugLens on the phone first. With a free Apple ID the app stops working after 7 days;
run the command again to renew it.

## Connect

- **Cable:** plug the phone in, tap Trust, and open PlugLens on both.
- **Wi-Fi:** click *Connect by Wi-Fi* on the PC and scan the code with PlugLens on the phone.

## Develop

| Folder | What it is |
|---|---|
| `crates/cli` | The PC app (Rust, GStreamer, egui) |
| `crates/protocol`, `crates/usb` | Packet format and USB connection |
| `ios` | The iPhone app (Swift) |
| `docs/DESIGN.md` | How it works and why |
| `TASKS.md` | What is done and what is next |

```
cargo test --workspace
pluglens fake-phone 127.0.0.1:7801        # a simulated phone
pluglens --tcp 127.0.0.1:7801 --no-webcam # the app, without touching the webcam
```
