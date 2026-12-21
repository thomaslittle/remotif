---
name: remotif-render
description: Use when creating or improving the look of a TV design with real-time GLSL shaders, pre-rendered looping video, or both; when baking, encoding, staging or verifying motion-graphics renders for the Remotif launcher.
---

# Rendering for the TV

Nothing limits what a design can show. Pick the path, build it at the quality the path allows, put it on
the actual TV, then look at it and iterate. Contract: [docs/designs.md](../../../docs/designs.md) ("Custom
shaders and video"); tools: [tools/render-kit](../../../tools/render-kit/README.md) and the MCP tools below.

## Choose the path

| The visual | Path |
| --- | --- |
| Reacts to focus, the clock, weather or other live state; interactive or environmental | Real-time: `shader.name = "custom"` with your own GLSL, or a built-in scene (`wormhole`, `outrun`, `liquid`, `orrery`, `planet`, `silk`, `atmos`) |
| Fixed atmosphere: nebulae, abstract flow, cinematic loops, anything heavy (many ray-march steps, volumetrics, 4K detail, motion blur, particle sims) | **Video**: bake offline, `shader.name = "video"`. Always smooth, any quality |
| A rendered world with live touches (focus parallax, time-of-day grade, a pulse on the hour) | Both: `custom` shader with `shader.video` and `videoAt(uv)` for the footage, your own code for the live part |

Default to video when nothing needs to be live: it is the highest-quality and the lowest-risk path. Use
real-time when the scene must respond. Develop either as a custom shader first (fast feedback on the TV),
then bake the heavy ones.

## Real-time custom shaders

`shader: {"name":"custom","source":"void main(){...}","speed":1,"loopSeconds":12,"params":[...],"colors":[5],"background":[2]}`.
The preamble supplies `vUV` and the uniforms (`uTime uLoop uIntro uAspect uFocus uSoftness uDeformation
uIntensity uColA1 uColA2 uColB1 uColB2 uHighlight uBgTop uBgBottom uP0..uP7`, `videoAt` with a video).
Write `void main()` and set `FRAGCOLOR`. GLSL ES 1.00 rules: constant loop bounds, no bitwise operators,
no dynamic uniform-array indexing.

Craft that separates a good shader from a great one:

- **Loop on `uLoop`.** Drive every cycle with `uTime * 6.2831853 / uLoop` (or integer multiples). The same
  source then loops seamlessly live and baked.
- **Fade in** with `smoothstep(0.0, 0.7, uIntro)`; **dither** the final colour with a hash (one 8-bit step)
  to kill banding in dark gradients; **tone-map** (`1.0 - exp(-col * k)`) rather than clamping.
- **Depth is what reads as quality**: parallax layers moving at different speeds, fog/haze that shifts colour
  with distance, a soft vignette, light that falls off, a rim or glow on edges. Flat motion looks like a
  screensaver; layered motion looks like a place.
- **Colour**: take the five `colors` from the design so the shader and native widgets share one palette;
  keep contrast calm where text sits (the left third by default) and let the subject live on the right.
- **Steer with `uFocus`**: add `uFocus * 0.1` to the camera so the d-pad nudges the world.
- **Budget**: the reference TV (Mali-G52) holds 60 fps at 800x450 with roughly 30-40 ray-march steps and a
  few noise octaves. Heavier code is fine: the launcher lowers the render size by a fifth (up to four
  times) when frames run long, and `read_shader_diagnostics` shows `renderSize` and `tier` so you see it.
  If the look needs the pixels, bake it instead.

Loop: write -> `preview_design` (read `summary.warnings`) -> `apply_design` -> `read_shader_diagnostics`
(compile errors carry your own line numbers; check `fps`) -> `capture_screen` and open the PNG.

## Video: bake, encode, stage

1. **Bake a shader**: `node tools/render-kit/bake-shader.mjs --shader scene.frag|design.json --out loop.mp4
   --seconds 10 --fps 30 --ss 2 --samples 4`. Check composition first with `--still 12 --out frame.png`.
   - `--ss 2` (or 3) supersamples for clean edges; `--samples 4 --shutter 0.5` adds true motion blur
     (use `--fps 60` for fast motion); lengths of 8-20 s loop well and stay around 5-10 MB per 10 s.
   - Seamless: motion periodic in `uLoop` needs no blend; otherwise `--crossfade 1.5`.
2. **Or render anything else** (fframes, HyperFrames, Blender, ffmpeg filter graphs) and run it through
   `node tools/render-kit/tv-encode.mjs --in render.mov --out loop.mp4 --crossfade 1.5`.
   For authored 3D or vector motion, use fframes: [tools/fframes-scenes](../../../tools/fframes-scenes/README.md)
   has a complete 3D scene (`neon-alley`) to copy. Render FFV1 `.mkv`, then `tv-encode.mjs`.
3. **Stage**: write the `.mp4` into the folder `list_media` names, call `stage_media {name}`; the file name
   without `.mp4` (lowercase, digits, dot, dash, underscore) is the media id. Read its `warnings`.
4. **Use**: `shader: {"name":"video","video":"<id>","deformation":0.4,"params":[0.3,0,0]}` (parallax
   amount, uP0 vignette, uP1 saturation, uP2 tint) or a `custom` shader with `"video":"<id>"` for your own
   grade. Keep a declared gradient background as the fallback.
5. **Verify** with `read_shader_diagnostics` (`video`, `videoPlaying`, `fps`) and `capture_screen`.

TV-safe encoding: H.264 High level 4.1, yuv420p, silent, 1920x1080, 30 or 60 fps, a keyframe every two
seconds. Other codecs or 4K may play on some TVs; stage warns, diagnostics confirm.

## Compose under native widgets

The launcher draws crisp native text, icons and the dock above the shader or video, so design the picture
and the layout together: keep the busiest area away from the clock and dock, add a scrim or a glass panel
(`text` widget with `style.background`) only where text needs it, and give the screensaver surface the
same background with a calmer arrangement. Use one entrance type and one focus motion for the whole
design; the render supplies the ambient motion, so set `ambient` to `none`.

## Motion principles that survive a TV

- Slow reads as premium. Backgrounds move at the pace of breathing: full cycles of 8-20 seconds, nothing
  that competes with reading. Reserve fast motion for transitions and one-off accents.
- Ease everything; no linear starts or stops. Overlap layers (stagger 60-180 ms) instead of moving all at once.
- Contrast in scale and speed creates depth: a large slow form, a mid-speed layer, small fast particles.
- Restraint with flashing: no strobing, no bursts faster than 3 per second; respect reduced motion
  (`reducedMotion: true` on the shader).
- Judge on the real TV from the real distance with `capture_screen`; a monitor preview hides banding,
  scaling softness and brightness problems.

## Limits and honesty

Real-time quality is bounded by the TV's GPU; video quality by the TV's decoder (1080p H.264 is safe).
`stage_media` writes only the launcher's media folder and changes no setting; nothing shows until the
person confirms a design that names the file. Report what the diagnostics and the captured screen show,
not what you intended.
