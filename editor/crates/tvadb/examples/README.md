# Offline cleanup safety acceptance

`cleanup-safety` drives the production Engine's snapshot, per-user inventory,
plan, apply and exact restore APIs through an in-process simulated ADB transport.
The transport has no process-launch or network implementation, so it cannot
contact a TV. It records every command and refuses unexpected ones. The journal
is flushed to an isolated evidence directory before simulated mutation.

From `editor/`:

```powershell
cargo run -p tvadb --example cleanup-safety -- C:/path/to/isolated-evidence
```

Exit0 and `result.json` with `status: PASS` mean all command-path cases passed.
Core/input/Home/network/setup/accessibility candidates must be refused, while an
allowed control must apply and restore its original Default state. The custom
preset exists only in this offline acceptance executable; the shipped `tvctl`
and Motif accept built-in reviewed presets, not arbitrary package IDs.

This is simulated-transport integration acceptance, not a unit test, native UI
test, physical remote check or hardware qualification. It does not establish
that a disabled package will always be recoverable on a real device. See the
single adoption inventory in `docs/cleanyourtv-delta.md` for pinned evidence and
retained before/after results.
