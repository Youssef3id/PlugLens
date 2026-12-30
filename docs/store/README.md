# App Store: what to enter and what to do

Limits: name and subtitle 30 letters, keywords 100, promotional text 170.

## Listing

| Field | Text |
|---|---|
| Name | PlugLens: Phone as PC Webcam |
| Subtitle | For Linux and Windows |
| Category | Photo & Video; second: Utilities |
| Price | Free, with ads |
| Keywords | `linux,windows,camera,usb,wifi,obs,stream,video call,4k,ubuntu,fedora,desktop,record,mirror` |
| Support URL | https://youssef3id.github.io/pluglens-site/ |
| Privacy policy URL | https://youssef3id.github.io/pluglens-site/privacy.html |

**Promotional text**

> Use the great camera you already own for video calls and streaming on Linux and Windows. By cable or Wi-Fi, with no account.

**Description**

> PlugLens turns your iPhone into a webcam for your Linux or Windows computer.
>
> Connect it with a USB cable or over Wi-Fi. On Linux, "PlugLens Camera" appears in your browser and video apps like any other webcam. On Windows, the free program OBS turns the picture into a webcam.
>
> • Up to 4K at 60 frames per second, on iPhones that support it
> • Choose the lens, zoom, focus, exposure and white balance from the computer
> • Flashlight, stabilization, flip and rotate
> • Encrypted Wi-Fi: scan a QR code once to connect
> • Show the iPhone's screen on the computer, with its sound
> • Record video on the iPhone and save it to Photos, no computer needed
>
> Private by design: the picture goes straight from your iPhone to your computer. There is no account and no server in between.
>
> Everything is free. There is one small ad on the start screen, and never one over the camera.
>
> The webcam needs the free PlugLens program on a Linux or Windows computer. Recording works without it.

## Questions Apple asks

- **App privacy:** PlugLens itself collects nothing, but Google's ads do. Choose: Coarse Location, Device ID,
  Product Interaction, Advertising Data, Crash Data and Performance Data. Purpose: Third-Party Advertising and
  Analytics. Linked to the user: yes. Used for tracking: no, because the ads are not personalised.
  Compare with [Google's list](https://developers.google.com/admob/ios/privacy/data-disclosure) before every version.
- **Encryption:** answered in `Info.plist`. The app only uses the encryption built into iOS.
- **Age rating:** the app contains advertising: yes. No or None to everything else.
- **Content rights:** no third-party content.
- **EU trader status:** an app that earns money needs this answer. A trader's address, phone and email are shown in the EU.

## Notes for the reviewer

> PlugLens has two uses.
>
> 1. Without a computer: tap "Record video", allow the camera and microphone, and tap the round button to start and stop. The video is saved to Photos.
>
> 2. With a computer: the iPhone becomes a webcam for a Linux or Windows computer running our free program. The attached video shows the app on a real iPhone and the computer together: connecting, the live picture in a video app, and changing the lens.
>
> The app needs no account. It uses the local network only after the user scans the QR code shown on their own computer.

## Screenshots

Take these on the iPhone, copy them to the PC, then run `scripts/store-screenshots.sh`.
It makes 1284x2778 and 1206x2622 pictures, for the large and the medium display.

1. The start screen: "Your phone is the webcam"
2. The live picture: "Live on your computer"
3. The recording screen: "Record without a computer"

## Steps

The owner of the Apple account:

1. Certificates, Identifiers & Profiles > Identifiers: register the App Group `group.dev.pluglens.app`, and the
   App IDs `dev.pluglens.app` and `dev.pluglens.app.ScreenShare`, both with that group.
2. App Store Connect > Apps > New App: iOS, bundle ID `dev.pluglens.app`.

Then:

3. AdMob: publish a European consent message under Privacy & messaging. The app and its banner exist already;
   their IDs are in `.github/workflows/app-store.yml`. Once the app is in the App Store, link it there. AdMob also
   wants `site/app-ads.txt` at the top of the website named in the listing, for example `pluglens.com/app-ads.txt`.
4. GitHub > Settings > Secrets and variables > Actions, add: `APPLE_TEAM_ID`, `ASC_KEY_ID`, `ASC_ISSUER_ID`, and
   `ASC_KEY_P8` (the whole text of the `.p8` file, from a key with the Admin role).
5. GitHub > Actions > App Store > Run workflow. First without "upload", then with it.
6. Test that build with TestFlight. Then fill in the listing and submit.
   Publish the new `site/privacy.html` before that.
