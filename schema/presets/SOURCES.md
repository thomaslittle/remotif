# Preset evidence and limits

Catalog entries contain their source, reason, vendor and risk. Package names are taken from primary working source or the identified real TV; no name is invented from a vendor prefix.

- Upstream MIT source: [Gathin23/tv-vibehack](https://github.com/Gathin23/tv-vibehack), checkout commit `19f3c224fe68843cb2ff0df3157b81622bbe1266`. Read `README.md` (Gotchas), `PROMPT.md`, `tools/disable.sh`, `tools/restore.sh` and the sole example `examples/xiaomi-mi-tv-4a/debloat.txt` from that upstream checkout. Xiaomi telemetry, content, cleaner, auto-install, preload and ask-first entries come directly from that example. Cast/voice/update entries were moved into ask-first so they are never removed by default.
- Sony evidence: a prior real-device apply/restore list (2026-10-17), plus a 2026-10-18 read-only enabled/disabled package inventory from a Sony BRAVIA 4K VH2. Only the listed promotion/demo surfaces are selected by defaults. Existing disabled entries are preserved; that helper is provenance, never a restore implementation.
- Google video-store identity is additionally listed in the [Universal Debloater Alliance catalog](https://github.com/Universal-Debloater-Alliance/universal-android-debloater-next-generation/blob/main/resources/assets/uad_lists.json). Games, streaming/video and Sony media/music players remain ask-first/OFF in EVERY preset, despite appearing in previous device cleanup lists.
- Stock Google TV Home identity was observed as the BRAVIA's actual resolved Home. Android TV launcher/recommendation names come from the upstream example. Their selection cannot bypass the separate safety gate: a new launcher must already work, and setupwizard/factory fallback must be ruled out. The BRAVIA has both RecoveryActivity and Settings FallbackHome, so stock launcher disable is blocked there.

Light/Clean/Max are category combinations. User edits override them; no operation runs for an unselected category or app. Private DNS is always OFF by default, as are all ask-first entries. Known vendor prefixes are used only to show unverified installed software in Unknown, review; those entries are never selected automatically. Additional TCL/Hisense entries require the exact source-backed build profiles below. Onn has no invented vendor list.

Hard-coded protection is enforced after selection and before execution. Settings, SystemUI, installer, Google core services, setupwraith, remote/input services, active keyboard, prior user Home and our new Home cannot be disabled through ordinary cleanup. Stock Home is governed only by its dedicated post-verification gate.

Restore reads the recorded snapshot, never this catalog. Editing a future preset cannot change what a saved session restores.

## Additional model/build evidence

[Gathin23/cleanyourtv](https://github.com/Gathin23/cleanyourtv/tree/f2a336a62965832daad607fa288e1d8f1de528d4), pinned commit `f2a336a62965832daad607fa288e1d8f1de528d4`, is MIT licensed, copyright 2026 Gathin. Its example inventories are compatibility provenance, not Remotif hardware verification or a claim that every upstream device is supported.

- [TCL 65C735 example](https://github.com/Gathin23/cleanyourtv/blob/f2a336a62965832daad607fa288e1d8f1de528d4/examples/tcl-65c735/debloat.txt): only manufacturer TCL, API 30, device `G05`, product `G05_4K_GB` and display/incremental build `AR2101` add three reviewable recommendation/message/demo candidates.
- [Hisense Android 11 example](https://github.com/Gathin23/cleanyourtv/blob/f2a336a62965832daad607fa288e1d8f1de528d4/examples/hisense-hismarttv-a4-android11/debloat.txt): only manufacturer Hisense, API 30, device `xiaoyushan`, build `RTT2.221108.001` and incremental `00.00.00.18` add the ACR and push-message candidates.

`editor/crates/tvadb/src/capabilities.rs` checks real device properties. Exact profile matches also protect platform/input/setup/remote services. A reported `tcl_mt5879_cn` device blocks Remotif Home installation and protects known required services. Fire OS retains Amazon Home and supports reviewed cleanup only. No retail-brand choice enables these profiles by itself. See [device coverage](../../docs/device-coverage.md) for actual TV testing.

## October 22 source refresh

The [adoption inventory](../../docs/cleanyourtv-delta.md) compares both historical
imports with frozen upstream `30626a8e4714f86bf837384b109b5c73ee736917`. The full
232-report corpus is bundled as **read-only community evidence**, with comments,
source hashes and MIT notice, in `schema/upstream/cleanyourtv/`. It does not feed
this executable catalog or automatically select packages. Existing TCL/Hisense
rules retain their original reviewed provenance.

New source notes distinguish G05 regional/vendor firmware even when AR2101 is
reported, place OTA dependencies inside some TCL services and describe optional
remote/casting/accessibility choices. The full report must be checked before a
new firmware-specific rule is adopted. Core-package protection follows the
additive boot-safety correction introduced upstream by
`22dc48fe21b1618f9b2fae448d991271d1d7277e`; Remotif keeps its broader existing
providers/setup/input/network protections. Setup now also excludes currently
enabled accessibility services, matching per-user cleanup. These restrictions
do not establish that every possible disable is safely recoverable.
