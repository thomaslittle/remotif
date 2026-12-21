# TV network setup evidence

Checked **2026-10-18**. This records what the primary sources actually cover, rather than treating a general Android guide as proof of a manufacturer's current firmware menu. All six brands currently have **unverified network setup** in `tvapp/src/setup.rs`. That status does not mean a device cannot connect. It means the complete, current brand-specific sequence is not established.

This is TV-side setup evidence, independent of the computer's operating system. The desktop app builds and passes tests locally on Windows. CI is set up to build and test it on Windows, macOS and Linux; those runs are pending. macOS and Linux have **not yet been tested with a real TV**. The Sony connection check below does not verify a macOS or Linux setup journey. See [device coverage](../README.md#what-the-preview-supports) for the hardware boundary and the [README](../README.md#build-from-source) for host setup and ADB discovery.

The app displays a numbered checklist, a visible verification note, a source URL and check date. General Google instructions are labelled as general. A `USB debugging` toggle by itself is **not** evidence that the TV listens over the network. `Wireless debugging` is conditional on the menu actually existing.

## Desktop app setup and connection tools (2026-10-25)

Normal setup starts with discovery, not manual address entry:

1. Keep the TV awake and on the same network as the computer. Open Remotif; its
   startup search reconnects remembered TVs and checks device/network discovery.
2. Choose the detected TV. The app says **Looking for your TV**, then
   **Choose your TV to continue**. Approve the TV’s prompt if one appears.
3. Follow the TV developer/debugging guide where needed, **Save first backup**,
   then **Go to Home**. Discovery depends on the TV and network; it is not a
   promise that every supported TV advertises itself automatically.

Manual address entry and wireless pairing are fallbacks when discovery cannot
find/connect the TV, as described under troubleshooting below.

### Packaged tools and source-build support

The complete Windows portable package carries its connection tools. The packager
requires/copies `adb.exe`, `AdbWinApi.dll`, `AdbWinUsbApi.dll`, notices and version
metadata. These are implementation/support details, not extra steps in normal
consumer onboarding.

The app resolves staged `platform-tools` beside the executable before SDK/PATH
fallbacks. Missing tools in a portable folder mean incomplete extraction/packaging;
restore the full package rather than making an SDK download a normal user step.
Windows is the only current portable release workflow. macOS/Linux source builds
must supply and stage their host tools with `scripts/stage.sh`; no equivalent
qualified portable release is established here. See [packaging](packaging.md).

## Advanced connection troubleshooting

Check the TV is awake, on the same network and has its documented debugging
connection enabled. Use **Look for my TV** first. If discovery still cannot find
it, use **Enter TV address → Address → Connect**. The form can be reopened at
**Settings → Connection → Advanced → Manual connection and pairing**. Use the
TV’s reported/documented connection address, not a universal port assumption.

If the TV offers Wireless debugging and a pairing code, choose **My TV shows a
pairing code**, enter **Pairing address** and **Pairing code**, then **Pair**.
Afterward use the main Wireless debugging screen’s connection address and
**Connect**. Pairing/connection addresses can differ; not every TV has this menu.

These commands are for developers or deliberate troubleshooting with an existing
ADB installation (including the packaged executable), not normal onboarding:

```text
adb pair <pairing-ip>:<pairing-port>   # only when the TV offers pairing
adb connect <connection-ip>:<connection-port>
adb devices
```

A TV that requires an initial USB connection needs its manufacturer’s documented
USB/network setup. Remotif’s connect form does not turn on a TV-side network
listener. Do not infer that USB debugging alone enables network access, or run
`adb tcpip` on every TV. Source-build prerequisites and staging remain documented
in the [README](../README.md#build-from-source) and [packaging guide](packaging.md).

## Shared primary evidence

- [Google Cast device registration](https://developers.google.com/cast/docs/registration), checked 2026-10-18: documents the modern `Settings > System > About > Android TV OS build` route; select the build repeatedly until developer mode is reported. This verifies the general menu, not every model's firmware or a network-debugging toggle. The app does not substitute the older `Device Preferences` path for Google TV.
- [Android Developers: Android Debug Bridge](https://developer.android.com/tools/adb#connect-to-a-device-over-wi-fi), checked 2026-10-18: documents same-Wi-Fi wireless pairing, `Wireless debugging`, and `Pair using pairing code`. Its current prerequisites distinguish Android 11+ **phones** from Android 13+ **TV/Wear OS**. An Android TV reporting SDK 31 therefore does not establish this menu. The illustrations are Pixel phone screens; they are not brand-specific TV evidence.
- [AOSP: Architecture of ADB Wifi](https://android.googlesource.com/platform/packages/modules/adb/+/refs/heads/main/docs/dev/adb_wifi.md), checked 2026-10-18: distinguishes legacy TCP, pairing, and secure connection services. Pairing and connection use separate listeners; their ports can differ. The app explains that the pairing dialog's address/code go in pairing fields, and the main Wireless debugging screen's connection address goes in the connection field afterward. This describes a protocol, not confirmed firmware availability for the six brands.
- [Google Cast: Android TV debugging](https://developers.google.com/cast/docs/android_tv_receiver/debugging), checked 2026-10-18, page last updated 2024-09-18: explicitly documents the authorization prompt `Allow USB debugging?`, checkbox `Always allow from this computer`, then `OK`, including the TCP/IP section. The app says “then confirm” to accommodate the TV's confirmation button. A paired wireless connection may not show this legacy authorization prompt. The same older page says retail devices may require an initial USB connection and TCP initialization; it does **not** prove that enabling USB debugging alone opens a network port. Its old Device/Preferences menus and developer-device port 4321 are not used as current consumer Google TV instructions.

## Brand coverage

| Brand | Official sources checked 2026-10-18 | Verified coverage | Still unverified |
| --- | --- | --- | --- |
| Sony Bravia Google TV | [Sony Google TV software-update guidance](https://www.sony.com/electronics/support/articles/00028577), [Google modern developer-menu guide](https://developers.google.com/cast/docs/registration) | Sony confirms `Settings > System > About` on Google TV. Google supplies the general build-selection instruction. A separate local read-only hardware check confirms that the tested Sony BRAVIA 4K VH2, SDK 31, already accepts a legacy TCP connection on port 5555. | **The exact network-debugging switch on this model is not yet confirmed.** Working TCP/getprop evidence cannot identify the on-screen toggle. No matching consumer Sony official network-toggle sequence was found. Do not claim this SDK 31 TV offers wireless pairing. |
| Google TV Streamer | [Google modern developer-menu guide](https://developers.google.com/cast/docs/registration), [Android generic wireless guide](https://developer.android.com/tools/adb#connect-to-a-device-over-wi-fi) | General modern build menu and conditional wireless-pairing workflow only. | No current Streamer-specific official network/debugging switch sequence found. Generic Android support does not verify this model's firmware menus. |
| Chromecast with Google TV | [Google Cast Android codelab, Testing Cast Connect](https://developers.google.com/cast/codelabs/cast-videos-android), [Google modern developer-menu guide](https://developers.google.com/cast/docs/registration), [older Google TV debugging guide](https://developers.google.com/cast/docs/android_tv_receiver/debugging) | The Google codelab specifically names Chromecast with Google TV and shows connection to the device's address on port 5555 after development setup. It usually locates the address under `Settings > Network & Internet >` the connected network. | The codelab links older development setup and does not verify the current firmware's network-enabling switch or wireless-pairing availability. Do not tell all current Chromecasts to use port 5555. |
| TCL Google TV | [TCL Google TV Walkthrough: Settings](https://support.tcl.com/en_US/us-googletv-common-questions/tcl-google-tv-walkthrough-settings), [Google modern developer-menu guide](https://developers.google.com/cast/docs/registration) | TCL's guide, based on 65QM850G, confirms `Settings` / `All settings` if shown / `System`, `About`, and `Android TV OS Build`. It points to `Home > Apps > User Manual` or `User Guide` on supported Q/QM/X11/RM models. Google supplies general build selection. | TCL warns menus vary by model, region and software. No official TCL TV network-debugging switch or pairing sequence found. TCL **mobile** USB-debugging FAQs were excluded; they cannot verify TV behavior. |
| Hisense Google TV | [Hisense official Google TV user manual ES-A232203A](https://files.hisense-usa.com/download/f256706c996c667f), [Google modern developer-menu guide](https://developers.google.com/cast/docs/registration) | The 2023 manual's Settings Overview (PDF page 19) confirms `Settings > System > About` and `Android TV OS build`. Google supplies general build selection. | No debugging text in this manual; no current official Hisense Google TV network-debugging sequence found. The manual itself warns that options differ by model/region/software. Hisense VIDAA and Roku instructions do not apply. |
| onn. Google TV | [Walmart's onn. Google TV product information](https://www.walmart.com/ip/15557424949), [Google modern developer-menu guide](https://developers.google.com/cast/docs/registration), [Android generic wireless guide](https://developer.android.com/tools/adb#connect-to-a-device-over-wi-fi) | Manufacturer/retailer listing establishes the Google TV product family only. Google's general developer and conditional pairing guides are the only setup evidence used. | No official onn. current developer/network-debugging sequence found. Product listings, user reviews and Google-hosted community replies do not verify firmware labels. onn. Roku TV instructions do not apply to Google TV streaming devices. |

Sony professional-display sources were found ([professional HTML5 developer guide](https://pro-bravia.sony.net/ja/software-solutions/building-html5-apps/guide/) and [LCD monitor/display help](https://helpguide.sony.net/tv/naep3/v1/en/print.html)). They describe debugging on other product families and are **not** evidence for consumer Bravia TVs. No such labels were copied into the checklist.

## Sony local evidence boundary

A read-only check on the tested TV recorded: Sony BRAVIA 4K VH2, SDK 31, `service.adb.tcp.port=5555`, `persist.adb.tcp.port=5555`, and an empty `persist.adb.tls_server.enable`. This confirms an existing legacy network connection, not how it was enabled. The exact on-screen switch has not been confirmed, so the in-app guide for this TV stays marked unverified instead of guessing a label. No device connections or changes were made while compiling this document.

## Error copy

`ConnectionIssue` accepts error classification from the UI/runtime; it does not diagnose by brand or alter a connection. A refusal **may** mean debugging is off or the connection port is wrong. Unauthorized points to the TV's authorization prompt. A timeout calls for checking the current address, same Wi-Fi and network isolation. None is presented as a uniquely proven cause. Brand-specific refusal copy preserves each source gap; TCL additionally points to its documented model manual. Generic authorization and same-network fixes stay shared because no official evidence supports inventing six different versions.
