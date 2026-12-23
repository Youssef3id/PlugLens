# App Store: what to enter and what to do

Limits: name and subtitle 30 letters, keywords 100, promotional text 170.

## Listing

| Field | Text |
|---|---|
| Name | PlugLens: Webcam for Linux |
| Subtitle | Your phone as a PC camera |
| Category | Photo & Video; second: Utilities |
| Price | Free |
| Keywords | `webcam,linux,camera,usb,wifi,obs,stream,video call,4k,pc,ubuntu,arch,fedora,desktop,record` |
| Support URL | https://youssef3id.github.io/pluglens-site/ |
| Privacy policy URL | https://youssef3id.github.io/pluglens-site/privacy.html |

**Promotional text**

> Use the great camera you already own for video calls and streaming on Linux. By cable or Wi-Fi, with no account and no ads.

**Description**

> PlugLens turns your iPhone into a webcam for your Linux computer.
>
> Connect it with a USB cable or over Wi-Fi, and "PlugLens Camera" appears in your browser and video apps like any other webcam.
>
> • Up to 4K at 60 frames per second, on iPhones that support it
> • Choose the lens, zoom, focus, exposure and white balance from the computer
> • Flashlight, stabilization, flip and rotate
> • Encrypted Wi-Fi: scan a QR code once to connect
> • Record video on the iPhone and save it to Photos, no computer needed
>
> Private by design: the picture goes straight from your iPhone to your computer. There is no account, no tracking and no server in between.
>
> The webcam needs the free PlugLens program on a Linux computer. Recording works without it.

## Questions Apple asks

- **App privacy:** Data Not Collected.
- **Encryption:** answered in `Info.plist`. The app only uses the encryption built into iOS.
- **Age rating:** answer No or None to everything.
- **Content rights:** no third-party content.

## Notes for the reviewer

> PlugLens has two uses.
>
> 1. Without a computer: tap "Record a video on this iPhone", allow the camera and microphone, and tap the round button to start and stop. The video is saved to Photos.
>
> 2. With a computer: the iPhone becomes a webcam for a Linux computer running our free program. The attached video shows the app on a real iPhone and the computer together: connecting, the live picture in a video app, and changing the lens.
>
> The app needs no account. It uses the local network only after the user scans the QR code shown on their own computer.

## Screenshots

Take these on the iPhone, copy them to the PC, then run `scripts/store-screenshots.sh`.
It makes 1284x2778 and 1206x2622 pictures, for the large and the medium display.

1. The start screen: "Your phone is the webcam"
2. The live picture: "Live on your computer"
3. The recording screen: "Record without a computer"

## Steps once the developer account is active

1. App Store Connect > Apps > New App: iOS, bundle ID `dev.pluglens.app`.
2. Users and Access > Integrations > App Store Connect API: make a key with the Admin role, which
   automatic signing needs. The `.p8` file can be downloaded only once.
3. GitHub > Settings > Secrets and variables > Actions, add: `APPLE_TEAM_ID`, `ASC_KEY_ID`,
   `ASC_ISSUER_ID`, and `ASC_KEY_P8` (the whole text of the `.p8` file).
4. GitHub > Actions > App Store > Run workflow, with "upload" on.
5. Test that build with TestFlight, then fill in the listing above and submit.
