# Remotif render kit

Everything an agent (Motif in the app, or your own through the MCP) needs to make a TV look
as good as a render can look, then put it on the screen.

Two paths, and they combine:

| | Real-time shader | Pre-rendered video |
| --- | --- | --- |
| How | `shader: {name: "custom", source: "<GLSL>"}` or a built-in scene, drawn by the TV's GPU every frame | `shader: {name: "video", video: "<id>"}`, a looping H.264 file decoded by the TV's hardware decoder |
| Quality ceiling | What a mid-range TV GPU holds at 60 fps (about 800x450 and a few dozen ray-march steps) | Unlimited: render offline at 4K, supersampled, motion-blurred, any step count |
| Cost on the TV | GPU every frame; the launcher lowers the render size if it runs slow | Nearly nothing; always smooth |
| Reacts to focus, clock, weather, state | Yes | No, except the video scene's parallax and a custom grade over `videoAt(uv)` |
| Use it for | Interactive and environmental scenes | Atmosphere, cinematic loops, anything that needs no live input |

Both use the same shader text, so a look can be developed live on the TV at low resolution and then
baked here with no limit.

## Setup

```
cd tools/render-kit        # in Motif's workspace: remotif-reference/render-kit
npm install                # playwright-core only; it drives your installed Chrome or Chromium
```

Needs Node 20+, ffmpeg and ffprobe on PATH (an H.264 encoder: x264, NVENC, VideoToolbox, VAAPI,
QSV, AMF or OpenH264; the kit picks the best), and Chrome or Chromium (`CHROME_PATH` to override).

## Bake a shader into a loop

```
node bake-shader.mjs --shader scene.frag --out loop.mp4 --seconds 10 --fps 30 --ss 2
node bake-shader.mjs --shader design.json --out loop.mp4 --seconds 8 --crossfade 1.5 --samples 4
```

`scene.frag` is a custom-shader body (see the preamble for the uniforms); a design JSON bakes whichever
scene its `shader` names, with its colours, speed and params. Key options:

- `--seconds`, `--fps 30|60`, `--width/--height` (default 1920x1080)
- `--ss 2|3` supersample for clean edges; `--samples 4 --shutter 0.5` for true motion blur
- `--crossfade 1.5` blends the end into the start so any scene loops; or make motion periodic in
  `uLoop` (which equals `--seconds`) and it loops perfectly with no blend
- `--still 12 --out frame.png` renders one frame at uTime 12 to check composition before spending minutes
- `--colors`, `--bg`, `--params`, `--speed`, `--softness`, `--deformation`, `--intensity`

Rendering time is roughly (width x height x ss^2 x samples) per frame; on a recent GPU a 6-second 4K
supersampled loop takes about a minute.

## Encode any other video

fframes (Rust, SVG/Skia), HyperFrames (HTML and GSAP through Chrome), Blender, After Effects or ffmpeg
filter graphs all work: render however you like, then

```
node tv-encode.mjs --in render.mov --out loop.mp4 --fps 30 --crossfade 1.5
```

Output: H.264 High level 4.1, yuv420p, silent, 1920x1080, a keyframe every two seconds, +faststart.
Pinned fframes 1.2.0 setup notes are in `../renderbench/authoring/fframes/README.md`; HyperFrames:
`npx hyperframes ...` per its README.

### fframes (authored 3D and vector motion)

[fframes](https://github.com/dmtrKovalenko/fframes) renders SVG frames with GPU Skia and, with its `3d`
feature, a PBR scene graph (lights, fog, a mirror floor, bloom, motion blur, extruded text, particles): a
12-second 1080p loop with 6-sample motion blur takes seconds. `tools/fframes-scenes/neon-alley` is a complete
worked example (a 3D cyberpunk alley). Render a lossless FFV1 `.mkv` from fframes, then `tv-encode.mjs` it.

## Put it on the TV (MCP)

1. `list_media` returns `staging_dir`, the only local folder the tools read. Write the `.mp4` there.
   The file name (lowercase letters, digits, dot, dash, underscore) is the media id.
2. `stage_media {name}` inspects it with ffprobe and pushes it to the TV's media folder.
3. Reference it: `"shader": {"name": "video", "video": "<id>"}`. `preview_design` warns if the id is not
   on the TV. `apply_design` and the person's **Confirm design** put it on screen.
4. `read_shader_diagnostics` shows the TV's measured fps and the video's decoder state;
   `capture_screen` saves what is really on the TV so you can look at it. Iterate.

See `.claude/skills/remotif-render/SKILL.md` for the craft: what to render, how to compose it under
native widgets, and how to judge it.
