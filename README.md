<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/remotif-wordmark-dark.svg">
    <img src="brand/remotif-wordmark-light.svg" width="340" alt="Remotif">
  </picture>
</p>

## Put your favorite apps first

Press Home on your TV remote. What do you reach for? Put those apps in the front row with Remotif for Windows. You can also turn off unused apps or use your phone as a remote.

[**Download for Windows x64**](https://github.com/thomaslittle/remotif/releases/download/v0.1.0-preview.20261220.2/Remotif-0.1.0-preview.20261220.2-windows-x64.zip) · [See the setup guide](https://thomaslittle.github.io/remotif/) · [Release notes and SHA-256](https://github.com/thomaslittle/remotif/releases/tag/v0.1.0-preview.20261220.2)

![Window Seat on a Sony BRAVIA, with Spotify selected next to Netflix, Twitch and Plex](web/landing/src/assets/tv/window-seat-1920.webp)

*Window Seat on a Sony BRAVIA.*

## Connect an Android TV or Google TV

1. Check the ZIP against the published SHA-256 before opening it. **Extract the entire ZIP** to a folder on your PC. Open **Remotif.exe**. This is an unsigned preview, so Windows may show an unknown publisher warning.
2. **Connect on your home network.** Keep the TV awake. On Google TV, open Settings → System → About and press **Android TV OS build** seven times. In Developer options, turn on **Wireless debugging** if available. Names vary by TV. If the TV shows a pairing code, choose **My TV shows a pairing code** in Remotif. Enter the pairing address and code, then choose **Pair**. Connect using the address on the main Wireless debugging screen. [Troubleshoot a missing TV](docs/setup-sources.md#advanced-connection-troubleshooting).
3. **Choose your TV** and approve your own computer on its screen. Save your first backup on this PC. Try the arrow buttons in **Live view** before changing anything.
4. **Make one change.** Open Designs, preview a layout and review the changes. Installing the included development-signed launcher is optional for remote control. Keep the original Home installed. If you already use a different build of Remotif Home, check signing compatibility before replacing it.
5. **Try Undo.** Restore the previous layout or re-enable a disabled app from its backup. Keep the records under `%APPDATA%\Remotif`. Disable debugging when you finish using the connection.

## Make your TV easier to use

Put the apps you open most often in the first row. Open **Designs** and choose **Window Seat** to start. If you share the TV, check that everyone can still find their favorites before you disable an app.

**Check your model first.** Under **TVs → Community device notes**, search 552 reports by model, OS or firmware. [Gathin](https://github.com/Gathin23) created [CleanYourTV](https://cleanyour.tv/), the source of the launcher foundation and these [community reports](https://github.com/Gathin23/cleanyourtv/tree/2dddc26058c59f5b308a4064d20b17be1346b105/examples). Reports are read-only and never select apps to disable. [Contribute your own report upstream](https://github.com/Gathin23/cleanyourtv/blob/main/CONTRIBUTING.md#1-add-your-tv-model).

## What the preview supports

- **Windows x64 and Android TV or Google TV.** Real hardware testing has focused on a Sony BRAVIA. Manufacturer restrictions vary. A community report alone cannot establish compatibility. Samsung Tizen, LG webOS and Roku cannot run Remotif Home.
- **Phone remote.** In Settings → Phone bridge, start the bridge and open the private pairing link on a phone on the same network. Stop the bridge when done. Treat the link as a password.
- **Second monitor** is experimental. It needs the matching launcher and a separate Virtual Display Driver (VDD by MTT) on Windows. Start at 1080p in TVs → Second monitor. Stop the session before disconnecting. This temporarily changes the TV picture mode. [Live video mirroring](docs/live-mirroring.md) has separate requirements.
- **Privacy.** Local TV controls work without signing in. Sharing and browsing community designs use a hosted service and require sign-in. Optional Motif features require a configured provider and may send prompts and TV context to it. Provider charges may apply. The ZIP excludes AI helpers, FFmpeg and scrcpy.
- **Updates.** Close the app and extract the next version into a new folder. Keep the entire bundle together. Removing the folder leaves backups intact.

## Build from source

Use Windows x64, Visual Studio C++ Build Tools, Rust with rustup, Node 24, JDK 21 and Android SDK platform 34 with Platform Tools. Set `ANDROID_HOME` to the SDK folder. From PowerShell at the repository root run

```powershell
cd web
npm ci
npm run build
cd ../launcher
.\gradlew.bat :app:assembleDebug
cd ../editor
cargo build --release --locked -p tvapp -p tvctl -p remotifd
cd ..
.\scripts\release.ps1 -Configuration release
```

The portable ZIP is in `editor/target/packages`. Run `npm run landing:build` in `web` for the standalone site. Verify the pinned report catalog offline with `python scripts/sync-cleanyourtv.py --check`.

[Design format](docs/designs.md) · [MCP and confirmations](docs/mcp.md) · [Windows packaging](docs/packaging.md) · [MIT license](LICENSE) · [CleanYourTV license](launcher/UPSTREAM-LICENSE) · [Third-party notices](editor/THIRD_PARTY_NOTICES.md)
