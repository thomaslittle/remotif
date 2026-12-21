# Launcher provenance

The launcher started from [Gathin23/tv-vibehack](https://github.com/Gathin23/tv-vibehack)
at commit `19f3c224fe68843cb2ff0df3157b81622bbe1266`, released under the MIT
license (see `UPSTREAM-LICENSE`).

Upstream provided the base launcher: app grid, dock, glass panels and the
inputs menu. Added in this project: the screensaver (`TvHomeDream`), weather
panel, NASA image backdrop, usage panel, greeting, Home-key service, and the
shared widget spec system in `core/`.

The Android application ID comes from the root `brand.json` (`dev.remotif.launcher`).
It installs alongside an existing `com.gathin.tvhome` build. Restore can still
uninstall a leftover `dev.tvstudio.launcher` or `com.gathin.tvhome` install that
was not on the TV when the session was saved. The Java package name and the
original attribution are kept as-is. `UPSTREAM-LICENSE` and
`FONT-LICENSE-OFL.txt` retain the upstream and font notices.