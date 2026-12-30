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
| Build and install the Android app (USB debugging on) | `bash scripts/android.sh` |
| Run the Android tests | `cd android && ./gradlew testDebugUnitTest lintDebug` |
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

## Share the screen with its sound (version 1.1)

- [x] A second program inside the app (`ios/Sources/ScreenShare`), installed from Linux
- [x] PC: larger preview, sound, turning; tested with `pluglens fake-phone ADDR --screen`
- [x] Picture and sound by cable on the iPhone
- [x] Start screen with choices; quality, 30 or 60 fps and sound chosen on the phone; volume on the PC
- [ ] Test on the iPhone: less delay, the new options, Wi-Fi, turning the phone, then the camera again
- [x] Share only the sound, without the screen; tested with `pluglens fake-phone ADDR --sound`
- [ ] Test on the iPhone: sound only, switching while sharing, and "Hear it only on the computer"
      (the phone's volume goes to zero, the PC still plays, and it comes back after stopping)
- [ ] Sharper picture of sideways apps. iOS 27 gives 888 x 1920 upright but only 410 x 888 sideways
      (12 Pro Max, measured), also when sharing starts sideways. The PC cannot repair that. To try:
      AirPlay (UxPlay builds on this PC, not tried with the phone yet; GPL, so it must stay a separate
      program), or capture over the cable like QuickTime
- [ ] Watch its memory during a game: iOS ends it above about 50 MB
- [ ] Build it on the Mac (GitHub Actions)
- [ ] Before release: add it to the privacy policy, help page and store texts
- [ ] Microphone together with the app sound

## Android (Android 10 and up)

Users install `PlugLens.apk` from the GitHub release. Wi-Fi needs nothing else; the cable needs USB debugging.

- [x] Webcam with the controls of the PC, screen and sound, sound only, QR code, own page design
- [x] PC: finds Android phones through `adb`; "Mirror window" with only the picture, for OBS
- [x] Tested in the emulator (Android 14): camera, screen, sound with the phone silent, turning, Wi-Fi
- [ ] Test on real phones: 1080p60 and 4K, all lenses, manual focus, exposure and white balance,
      flashlight, HEVC, scanning the code, heat
- [ ] Test on Android 10 and on 15 or newer
- [ ] Record video on the phone, like the iPhone app
- [ ] You: a signing key that you keep safe, see `docs/RELEASE.md`

## Milestone 5: microphone

- [ ] iPhone microphone available as a mic on the PC
- [ ] Done when: sound and picture stay within 40 ms of each other for 30 minutes

## Milestone 6: extras (choose what you want)

- [ ] Start by itself when the iPhone is plugged in
- [ ] Wi-Fi mode, encrypted, paired by scanning a QR code (written; test on the iPhone)
- [ ] Recording
- [ ] Background blur and colour filters (LUTs)
- [x] Installer script with an app menu icon

## Milestone 7: publish as open source

Free for everyone under the GPL-3.0; only the App Store version has an ad. People install it from GitHub: one command on the
PC, an APK on Android, and `iphone.sh` with their own Apple ID on the iPhone.

- [x] License, install scripts, guides, automatic checks and releases (written)
- [x] Both workflows run on GitHub; `install.sh` tried on clean Ubuntu and Arch, `iphone.sh` on an iPhone
- [x] Repository is public, first release v0.1.0
- [ ] Try `install.sh` on Fedora and openSUSE, and `PlugLens.apk` on a real phone

- [x] Choose a name without "iPhone" (Apple's trademark): PlugLens
- [ ] Check PlugLens for existing trademarks before paying for anything
- [ ] Record video on the phone, so the app is useful without a PC (written; test on the iPhone:
      sound, both cameras, 4K, turning the phone, saving to Photos, then the webcam again)
- [x] Privacy manifest, encryption answer, iPhone only, icon catalogue
- [x] App Store build on a rented Mac: "App Store" in GitHub Actions
- [x] App Store version with one small ad on the start screen (written; `ios/store.yml`)
- [ ] Build that version on the Mac: GitHub > Actions > App Store, without "upload"
- [ ] You: the steps in `docs/store/README.md` for the Apple account and AdMob
- [ ] Sign and upload that build
- [ ] Test on the iPhone with TestFlight: the ad, the consent question in Europe, and no ad while sharing the screen
- [x] Store texts and the steps to submit: `docs/store/README.md`
- [ ] You: real screenshots for `scripts/store-screenshots.sh`, and a demo video for the reviewer
- [x] `.deb` package and a one-command install script
- [ ] AUR package
- [x] Publish `site/` (help and privacy policy): https://youssef3id.github.io/pluglens-site/
      After changing `site/`, copy it to the public repo `pluglens-site` too
- [ ] Landing page: screenshots, demo video, PC install steps
- [x] Only for the App Store: a developer account
- [x] Windows 10: the app, the iPhone cable, Wi-Fi, an installer, and help with Apple's driver.
      OBS makes the webcam from the mirror window. Tested under Wine only so far
- [ ] You: try it on a real Windows 10 PC with the iPhone on the cable and by Wi-Fi
- [ ] Windows: a webcam of our own (DirectShow), so that OBS is not needed
- [ ] Windows: bring `adb`, for Android phones on the cable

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
