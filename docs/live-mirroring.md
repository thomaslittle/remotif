# Live mirroring

Remotif uses the **scrcpy 3.3.4 video-only H.264 protocol** and a local FFmpeg decoder resolved through the existing video export path (beside Remotif, then PATH). Neither helper is automatically downloaded or installed. Missing or incorrect helpers leave screenshot preview available.

The same protocol now also backs the phone bridge's live preview (`editor/crates/remotifd/src/h264.rs`), which reuses `tvadb::mirror` for the stream header, packet framing, server arguments, forward naming, handshake retry and adaptation ladder. There is one protocol implementation, not two: the desktop decodes with FFmpeg in-process, the bridge relays the access units over a WebSocket and the web app decodes them with WebCodecs. See mobile web for the phone path and its measured rate.

Place a user-supplied `scrcpy-server-v3.3.4` beside the executable. Its required SHA256 is `8588238c9a5a00aa542906b6ec7e6d5541d9ffb9b5d0f6e1bc0e365e2303079e`. The bridge looks for it via `--scrcpy-server`, `REMOTIF_SCRCPY_SERVER`, beside `remotifd`, or as `scrcpy-server-v3.3.4` in the bridge data folder, and verifies the same digest before pushing.

- [Official artifact](https://github.com/Genymobile/scrcpy/releases/download/v3.3.4/scrcpy-server-v3.3.4)
- [Official release API and artifact digest](https://api.github.com/repos/Genymobile/scrcpy/releases/tags/v3.3.4)
- [Pinned protocol documentation](https://github.com/Genymobile/scrcpy/blob/v3.3.4/doc/develop.md)
- [Pinned options](https://github.com/Genymobile/scrcpy/blob/v3.3.4/server/src/main/java/com/genymobile/scrcpy/Options.java)
- [Pinned Streamer](https://github.com/Genymobile/scrcpy/blob/v3.3.4/server/src/main/java/com/genymobile/scrcpy/device/Streamer.java)
- [Pinned DesktopConnection](https://github.com/Genymobile/scrcpy/blob/v3.3.4/server/src/main/java/com/genymobile/scrcpy/device/DesktopConnection.java)
- [Pinned server lifecycle](https://github.com/Genymobile/scrcpy/blob/v3.3.4/server/src/main/java/com/genymobile/scrcpy/Server.java)

No server binary was downloaded or executed during implementation verification. Startup, navigation, and TV selection never start video. The user requests a preview, reviews the separately saved identity snapshot and exact temporary operations, then confirms for the same selected TV. The existing Apply/Undo backup pointer is preserved. Confirmation rechecks identity before creating an exclusive directory, pushing the hash-verified server, allocating an unused forward, and starting video. APK installation, remote input, audio, power changes, stay-awake changes, and clipboard sync are disabled.

Stop, inspector dismissal, another screen hiding the inspector, busy work, disconnect, device changes, and app disposal cancel video. The socket and owned local process handles close; only the recorded forward (after checking ownership), server file, and exclusive directory are removed. If the TV is unreachable, cleanup remains visibly pending with a durable resource journal and an explicit retry. Temporary cleanup is not a permanent Undo action. Abrupt host crash recovery is manual: inspect the saved journal before removing its exact resources.

Start and cleanup authorization compare stable hardware fields: serial (`ro.boot.serialno`, otherwise `ro.serialno`), manufacturer, model and product device when available. Missing/unknown serials or changed identity fail closed. Unrelated runtime properties do not prevent cleanup; the complete original property dump stays in the safety snapshot and resource journal for diagnostics.

Normal Quit, OS window close and last-window/view disposal coordinate the owned worker handles through the same five-second shutdown barrier. Cancellation stops new sessions, closes/reaps owned local children, and allows a cleanup pass with a three-second total command deadline. SIGTERM and SIGINT take the same Quit path. Each session's journal (saved before every remote acquisition), safety snapshot and server copy live in its own `snapshots/<tv>/<time>/` folder, which is removed once the TV side is clean; if cleanup fails or the worker deadline expires the folder stays and the app logs it. No unrelated process/forward is touched. After a crash or kill, the first time the app sees each TV it stops any Remotif mirror server, removes this adb server's `scrcpy_*` forwards for it and every `/data/local/tmp/remotif-mirror-*` folder, and then deletes that TV's leftover mirror-only session folders.

The startup dummy byte is polled on the same accepted socket across 200ms read timeouts until cancellation or the overall five-second deadline. It is never redialled solely because the accepted socket is slow. A closed pre-listener forwarded channel may still be retried; an invalid handshake fails.

The forward video socket sends a dummy byte, no device metadata, then big-endian H264 fourcc/width/height. Packets have a big-endian config/key/PTS u64 and length u32, followed by Annex B H.264. Config is bit 63; PTS uses the lower 62 bits, and bit 62 marks a key frame. Other server versions are rejected by checksum. Both surfaces ask the encoder for a key frame every second (`video_codec_options=i-frame-interval:int=1`); the scrcpy default of ten seconds would leave a phone that joins mid-stream blank for that long.

The `scid` is parsed by the server as base 16 and must be a non-negative 31-bit value (`0x00000000`–`0x7fffffff`); anything larger fails the server's start with `NumberFormatException`.

Packets are capped at 4 MiB. Decoded dimensions are positive and at most 1920 per axis, with at most 2,073,600 pixels total. PPM headers are at most 128 ASCII bytes (P6/255); RGB and RGBA allocations are bounded at 6,220,800 and 8,294,400 bytes. FFmpeg uses one decoder thread, max_pixels=2073600, max_alloc=16777216. There is no packet channel; OS pipes apply backpressure and the UI reads one replaceable latest frame. Streaming frames bypass screenshot crossfades. Truncated/invalid frames are rejected. EOF or five seconds without decoded progress trigger cleanup and screenshot fallback.

Adaptation measures relative PTS versus local packet arrival/write progress. Fifteen packets with over 250ms relative backlog request a lower profile; 30 stable seconds allow a step up. Desktop profiles: 1920px/8Mb/s/60fps, 1280px/4Mb/s/30fps, 960px/2Mb/s/30fps. The bridge uses the same code with a LAN ladder: 1280px/6Mb/s/60fps, 960px/4Mb/s/60fps (default), 720px/2Mb/s/30fps. At most four restarts occur per confirmation; the bridge holds the calmer level after four changes a minute.

Measured on the Sony BRAVIA 4K VH2 (Android 12): the MediaTek H.264 encoder sustains about 20 megapixels/s — 10 fps at 1920×1080, 22 fps at 1280×720, 36 fps at 960×544 and 38 fps at 720×408 for the same moving content. Resolution, not the network, is the limit. These are configured limits plus these measurements, not a promise for other TVs.

Protected apps such as Netflix may show black. A mostly-black heuristic cannot distinguish DRM from a dark scene; screenshots cannot bypass protection either. **30–60fps and 50–100ms latency remain unmeasured hardware targets for the desktop's in-process path.** Measured for the phone bridge: 30.6 fps at 960×544 with 1.4 Mb/s and a 24 ms p50 frame gap; client decode in Chrome added 220–340 ms p50 on the development PC (software decoder). Queued hardware checks: first frame/encoder support, actual fps and latency on a phone with hardware decode, Wi-Fi adaptation, DRM/dark scenes, reconnect, Stop, disconnect and cleanup.

Repeated start/stop cycles can leave this TV's MediaTek encoder refusing to start (`MediaCodec… start failed`), after which scrcpy and `screenrecord` both fail until the TV reboots. It reproduced after roughly twenty sessions in a row while measuring. The bridge therefore closes the video socket first and lets the server exit on its own for up to 1.5 s before killing it; normal viewing is one session per viewing period.

scrcpy is by Genymobile and contributors under [Apache-2.0](https://github.com/Genymobile/scrcpy/blob/v3.3.4/LICENSE); its license text is retained in `docs/third-party/scrcpy-LICENSE.txt`. Remotif implements the documented protocol; no scrcpy client source was copied. FFmpeg is externally supplied; its license depends on the build. Existing staging scripts record its version/license when copying an exporter.

The synthetic H.264 fixture is FFmpeg testsrc2, 160x90, eight frames, libx264 constrained baseline. It contains no TV footage or personal data and is used only by the existing fake/headless journey.
