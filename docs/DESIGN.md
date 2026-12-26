# PlugLens: design

Progress is tracked in [`TASKS.md`](../TASKS.md).

## Goal

Connect an iPhone to a Linux PC and have it appear as a normal webcam (and mic) in
Chrome, Firefox, Discord and OBS, at up to 4K60, with camera controls on the PC.
Camo Studio only ships for macOS and Windows, so this fills a real gap.

## Key decisions

| Topic | Decision | Why |
|---|---|---|
| Reverse engineering | Do not decompile Camo. Build from public APIs and open-source references | Camo's EULA forbids it, and nothing we need is secret |
| PC app | Rust | Good fit: long-running, low latency, no GC pauses |
| iPhone app | Small Swift app | Camera and encoder are Apple frameworks; Rust there adds bridging, not speed |
| Video | HEVC (H.264 from the iPhone 6s and first SE, which cannot encode HEVC), hardware encoded on the phone, hardware decoded on the graphics card | See "What full quality means" |
| Transport | USB first, Wi-Fi later | Stable, private, no network setup |
| PC media pipeline | GStreamer through `gstreamer-rs` | One library covers NVIDIA decode, V4L2 and PipeWire output |
| Webcam output | `v4l2loopback` first, native PipeWire later | `/dev/video*` works in the most apps, including Discord |

Speed comes mainly from the hardware encoder and decoder and from never queueing old
frames. Rust keeps our own overhead small; it does not make the video itself faster.

## What "full quality" means

The iPhone is connected at USB 2.0 speed: 480 Mbit/s in theory, less in practice.

| Format | Uncompressed (NV12) | Fits USB 2.0? | HEVC target |
|---|---|---|---|
| 1080p30 | 746 Mbit/s | No | 20 Mbit/s |
| 1080p60 | 1,493 Mbit/s | No | 40 Mbit/s |
| 4K30 | 2,986 Mbit/s | No | 60 Mbit/s |
| 4K60 | 5,972 Mbit/s | No | 100 Mbit/s |

The stream must be compressed. At these HEVC bitrates it should look very close to
the source; the bitrates are starting points to tune by eye. Call apps usually reduce
video to 1080p or lower themselves, so 4K mostly benefits OBS and recording.

## Architecture

```
iPhone (Swift)                           Linux (Rust)
AVFoundation capture                     usbmuxd client
  -> VideoToolbox HEVC encoder             -> frame parser
  -> TCP listener on 127.0.0.1  == USB ==> -> newest-frame-wins queue
  <- control commands           <=======   -> nvh265dec (CPU fallback)
AVAudioEngine mic                          -> v4l2loopback / PipeWire camera
                                           -> PipeWire virtual microphone
```

The phone listens; the PC connects through `usbmuxd`. In USB mode nothing is exposed on
the network.

### Wire protocol (v1)

One TCP connection. Video goes phone to PC and commands go PC to phone, so a big frame
cannot delay a command.

- Media packet: magic, version, type (video config / video / audio), flags (keyframe),
  capture timestamp, payload length, payload. The parser enforces a maximum length.
- Control: JSON packets. The PC always sends the complete settings, so nothing gets out of
  step after a reconnect. The phone reports its lenses, ranges and live values.
- If the PC falls behind, drop frames up to the next keyframe and request one.

### Wi-Fi

The phone scans a QR code shown by the PC and then calls the PC on TCP port 7798 with TLS 1.3.
The code holds the PC's address, the SHA-256 of its certificate (so the phone knows the PC) and
a random token (so the PC knows the phone). After that the packets are the same as over USB.
The port is open only while Wi-Fi is allowed in the app.

### Layout

```
crates/protocol   packet types and parser, no I/O
crates/usb        usbmuxd client
crates/cli        the program: webcam.rs (decode, output, reconnect), gui.rs, settings.rs
ios/              Swift app
```

### Windows

The same program, with these differences:

- Apple's service listens on `127.0.0.1:27015` and speaks the `usbmuxd` protocol. Windows does not come
  with it, so when an iPhone is plugged in but not reachable, `crates/usb/src/apple.rs` finds out why
  and the window offers Apple's installer.
- There is no virtual webcam yet. OBS captures the mirror window, so the preview has every pixel.
  Windows 10 needs a DirectShow camera for this; the newer system call exists only in Windows 11.
- `packaging/windows.sh` puts the parts of GStreamer that we use next to the program.

## Risks

- **iOS stops the camera in the background.** The app must stay open; it will have a
  dim-screen mode.
- **Heat at 4K60.** Watch the phone's thermal state and step down rather than stutter.
- **`v4l2loopback` format changes.** Keep the output size fixed per session, and hold
  the device open with a placeholder image when the phone disconnects.
- **Kernel updates** can break the loopback module; the LTS kernel is the fallback.

## References

All MIT licensed. If we copy code rather than ideas, we keep their notices.

- [LanCam](https://github.com/joeyy67/LanCam): Swift + C++, HEVC over Wi-Fi. Closest
  design to ours; very new and unproven, and has no USB mode in its README.
- [simple-iphone-webcam-linux](https://github.com/JoshM2/simple-iphone-webcam-linux):
  Swift + Python, MJPEG over USB. Useful for the USB and build setup.
- [iphone-webcam-linux](https://github.com/theophile-wallez/iphone-webcam-linux): shell
  scripts around an App Store app; documents `v4l2loopback` pitfalls.
- [idevice](https://github.com/jkcoxson/idevice): Rust crate for `usbmuxd`; reference only.
- [xtool](https://github.com/xtool-org/xtool): build option B.
- [Camo pricing/features](https://camo.com/pricing), [Camo terms](https://camo.com/terms)
  (clause 33).

## Decisions made

1. Build option B: `xtool` on this PC. It works; no GitHub repo or Mac is needed.
2. Free Apple ID, so the app is reinstalled every 7 days.
3. Linux is the only PC target (assumed; not yet confirmed).
4. The USB client is our own small `crates/usb`, not the `idevice` crate, because only
   two `usbmuxd` messages are needed.

## Colours

Three colours, in both apps and the icon: ink `#14171F`, paper `#F7F4EE` and coral `#F4512C`.
Greys are mixes of ink and paper. Dark mode is ink with paper text, light mode the reverse.
Coral is only for what is live, chosen or needs attention, always with ink text on it.
