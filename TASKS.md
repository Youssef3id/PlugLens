# PlugLens: task list

The map for this project. Work from top to bottom and tick each box when it's done.
Design details are in [`docs/DESIGN.md`](docs/DESIGN.md).

Works today: webcam up to 4K60 by cable, Wi-Fi with a QR code, preview and controls.

## Commands

| What | Command (run from the project folder) |
|---|---|
| Install or update the PC app and its menu icon | `bash scripts/install-app.sh` |
| Remove the PC app | `bash scripts/install-app.sh --remove` |
| Open the window with the Wi-Fi QR code | `pluglens --wifi` |
| Use the webcam without the window | `./target/release/pluglens start` |
| Test the iPhone link | `./target/release/pluglens probe` |
| List connected iPhones | `./target/release/pluglens devices` |
| Build and install the iPhone app (close the app on the phone first) | `bash scripts/xtool.sh dev run --usb` |
| Sign in to Apple again | `bash scripts/xtool.sh auth` |
| Build the PC program | `~/.cargo/bin/cargo build --release` |
| Run the PC tests | `~/.cargo/bin/cargo test --workspace` |

The iPhone app **expires 7 days after it was last installed** (free Apple ID). Run the
install command again to renew it. 

## Milestone 1: connect the iPhone and PC (done)

- [x] Install `usbmuxd`, the virtual webcam driver, Rust, Swift and `xtool`
- [x] Build the iPhone app on Linux without a Mac
- [x] Sign it and install it on the iPhone
- [x] Send data both ways over USB: about 336 Mbit/s, under 1 ms typical round trip

## Before milestone 2 (you)

- [x] Reboot the PC
- [x] Check that the webcam exists: `v4l2-ctl --list-devices` shows "PlugLens Camera"

## Milestone 2: first real webcam picture

Claude:
- [x] iPhone app: capture the camera at 1080p30 and compress it as HEVC
- [x] iPhone app: send video over USB, dropping old frames instead of falling behind
- [x] PC: receive the video and decode it on the NVIDIA card
- [x] PC: send the picture to the "PlugLens Camera" webcam
- [x] PC: add `pluglens start`, and reconnect by itself (tested with a simulated phone)

You:
- [x] Tap **Allow** when the iPhone asks for camera access
- [ ] Choose "PlugLens Camera" in Chrome and in Discord

Done when:
- [ ] A 30-minute call works in Chrome and in Discord
- [ ] The picture returns by itself after unplugging and replugging
- [ ] The delay from camera to screen has been measured (goal: under 80 ms at 1080p60)

## Milestone 3: full quality

- [ ] 1080p60, 4K30 and 4K60, on the lenses that support them (4K60 works on the 12 Pro Max main camera: 60 fps, 40 s without a dropped frame)
- [ ] Lower the quality smoothly if the iPhone gets too hot
- [ ] Done when: each mode runs 30 minutes with under 0.1% of frames dropped

## Milestone 4: controls and a PC window

- [x] Live preview window on the PC
- [ ] Live preview on the iPhone screen (written; test on the iPhone)
- [ ] Choose the lens, zoom, focus and flashlight (written; test on the iPhone)
- [ ] Exposure, ISO and white balance (written; test on the iPhone)
- [x] Flip, rotate, colour and saved presets
- [ ] Resolution up to 4K, 24/30/60 fps, stabilization and HDR (written; test on the iPhone)
- [ ] App icon on the iPhone (built; needs installing)
- [ ] Dim-screen mode on the iPhone (written; test on the iPhone)

## Older iPhones (iOS 15 and up: iPhone 6s and later)

- [x] Build for iOS 15; H.264 for phones without an HEVC encoder; 720p front cameras
- [ ] Test on a phone with iOS 15 or 16: picture, turning the phone, rotation lock
- [ ] Test H.264 on an iPhone 6s or first SE, and measure the delay
- [ ] Test again on the 12 Pro Max

## Milestone 5: microphone

- [ ] iPhone microphone available as a mic on the PC
- [ ] Done when: sound and picture stay within 40 ms of each other for 30 minutes

## Milestone 6: extras (choose what you want)

- [ ] Start by itself when the iPhone is plugged in
- [ ] Wi-Fi mode, encrypted, paired by scanning a QR code (written; test on the iPhone)
- [ ] Recording
- [ ] Background blur and colour filters (LUTs)
- [x] Installer script with an app menu icon

## Milestone 7: publish and earn

Free for everyone with every feature. Income: one ad when the app opens, and $4.99 once to
remove ads. No subscriptions, and never an ad while the camera runs.

- [x] Choose a name without "iPhone" (Apple's trademark): PlugLens
- [ ] Check PlugLens for existing trademarks before paying for anything
- [ ] Decide: is the Linux app open or closed source?
- [ ] Record video on the phone, so the app is useful without a PC (written; test on the iPhone:
      sound, both cameras, 4K, turning the phone, saving to Photos, then the webcam again)
- [x] Privacy manifest, encryption answer, iPhone only, icon catalogue
- [x] App Store build on a rented Mac: "App Store" in GitHub Actions
- [ ] Sign and upload that build (needs the developer account)
- [x] Store texts and the steps to submit: `docs/store/README.md`
- [ ] You: real screenshots for `scripts/store-screenshots.sh`, and a demo video for the reviewer
- [ ] AUR and `.deb` packages, plus a one-command install script
- [x] Publish `site/` (help and privacy policy): https://youssef3id.github.io/pluglens-site/
      After changing `site/`, copy it to the public repo `pluglens-site` too
- [ ] Landing page: screenshots, demo video, PC install steps
- [ ] Only with ads: tracking permission, consent for users in Europe, new privacy policy
- [ ] You: join the Apple Developer Program (about $99 a year); an AdMob account only when adding ads
- [ ] Ad on opening, limited to once every few hours; never when the PC is connected
- [ ] $4.99 purchase that removes ads, with "Restore purchase"
- [ ] Later: Windows version

## If something goes wrong

| Problem | Fix |
|---|---|
| "stopped answering" or "app is not open" | Unlock the phone and open PlugLens |
| "no iPhone found" or "usbmuxd is not running" | Replug the cable, unlock the phone, tap Trust |
| Install stays at "Installing 100%" | If the app was open, close it and run the install again. If it was closed, wait 10 seconds, press Ctrl+C and open the app |
| The picture is sideways | Turn the phone sideways (landscape) |
| Plugging in the iPhone breaks the internet | Fixed on this PC: the "iPhone USB hotspot" network no longer connects by itself. If it returns, turn off Personal Hotspot on the iPhone |
| "already running on this PC" | Close the other PlugLens window or `pluglens start` |
| Wi-Fi does not connect | Allow it in the firewall: `sudo ufw allow 7798/tcp comment PlugLens`. If the PC's address changed, scan the code again |
| The phone app is open but the PC says it stopped answering | Delete the old iPhone Cam app and update PlugLens on both sides |
| It keeps disconnecting | Try another USB port, then another cable |
| "Untrusted Developer" | Settings > General > VPN & Device Management > Trust |
| The app no longer opens after a week | Run the install command again |
| Apple login fails with 503 or "connection reset" | Wait a few minutes and try once more |
