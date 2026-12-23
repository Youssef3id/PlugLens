# PlugLens

Use an iPhone as a high-quality webcam on Linux, by USB cable or Wi-Fi.

- Up to 4K at 60 fps, in any app that can use a webcam: Chrome, Firefox, Discord, OBS
- Live preview and full control from the PC: lens, zoom, focus, exposure, white balance,
  flashlight, stabilization, HDR, colour, flip and rotate
- The phone's screen and sound on the PC, or only its sound. **Mirror window** shows just the
  picture, to record in OBS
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

PlugLens needs iOS 15 or newer, so it is made for the iPhone 6s and every later model. The
lenses, resolutions and controls on offer depend on the phone. Only the 12 Pro Max has been
tested so far.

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
| `site` | Help and privacy policy pages |
| `docs/store/README.md` | App Store texts and steps |
| `docs/DESIGN.md` | How it works and why |
| `TASKS.md` | What is done and what is next |

```
cargo test --workspace
pluglens fake-phone 127.0.0.1:7801        # a simulated phone
pluglens fake-phone 127.0.0.1:7801 --h264 # the same, as an old iPhone without HEVC
pluglens --tcp 127.0.0.1:7801 --no-webcam # the app, without touching the webcam
```
