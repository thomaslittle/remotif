#!/usr/bin/env node
// Bake a Remotif shader into a seamless, TV-ready looping video.
//
//   node bake-shader.mjs --shader scene.frag|design.json --out loop.mp4 [options]
//
// The shader is the same text the launcher runs in real time (a custom-shader body, or a design
// document whose "shader" object names a built-in scene or carries "source"), so a look can be
// developed live on the TV at low resolution and then baked here with no step, resolution or
// frame-time limit. Options:
//   --seconds 10        loop length; also uLoop, so motion periodic in uLoop loops perfectly
//   --fps 30            30 or 60
//   --width 1920 --height 1080
//   --ss 2              supersample 2x2 (or 3x3) and box-filter down: clean edges, 4x/9x the render time
//   --crossfade 1.5     blend the last N seconds into the start, to loop a non-periodic scene
//   --speed 1           uTime multiplier (a design's shader.speed is used when given a design)
//   --colors a,b,c,d,e  five #RRGGBB colours (design files carry their own)
//   --bg top,bottom     two #RRGGBB colours
//   --params 1,2,3      uP0..uP7
//   --softness --deformation --intensity    0..1
//   --encoder name      force an ffmpeg encoder (default: best available)
//   --samples 4         motion blur: average this many sub-frame renders per frame (1 = off)
//   --shutter 0.5       fraction of a frame the virtual shutter stays open (0.5 = 180 degrees)
//   --start 0           first uTime second to render (to skip an intro or choose a moment)
//   --still 5           render one PNG at uTime=5 instead of a video (--out something.png)
import { chromium } from 'playwright-core';
import { spawn } from 'node:child_process';
import { readFileSync, existsSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { ffmpegPath, tvOutputArgs } from './encode.mjs';

const here = dirname(fileURLToPath(import.meta.url));
// A packaged kit carries its GLSL beside the script; inside the repo it reads the launcher's assets.
const assets = [join(here, 'shaders'), resolve(here, '../../launcher/app/src/main/assets/shader')].find(existsSync);
if (!assets) throw new Error('shader files not found next to bake-shader.mjs or in launcher/app/src/main/assets/shader');

const argv = process.argv.slice(2);
const opt = (name, fallback) => {
  const i = argv.indexOf(`--${name}`);
  return i < 0 ? fallback : argv[i + 1];
};
const num = (name, fallback) => Number(opt(name, fallback));

const input = opt('shader');
const out = opt('out');
if (!input || !out || argv.includes('--help')) {
  console.error(readFileSync(fileURLToPath(import.meta.url), 'utf8').split('\n').slice(1, 30).map((l) => l.replace(/^\/\/ ?/, '')).join('\n'));
  process.exit(input && out ? 0 : 2);
}

const hex = (h) => {
  const m = /^#?([0-9a-f]{6})([0-9a-f]{2})?$/i.exec(String(h).trim());
  if (!m) throw new Error(`bad colour ${h}`);
  return [0, 2, 4].map((i) => parseInt(m[1].slice(i, i + 2), 16) / 255);
};
const list = (s) => String(s).split(',').map((x) => x.trim());

// ---- the scene -----------------------------------------------------------------------------
let body;
let preamble = true;
let cfg = {
  speed: 1, softness: 0.5, deformation: 0.5, intensity: 0.8,
  colors: ['#2C96A4', '#0D3A4A', '#8E2A58', '#04060C', '#BFF8FF'], background: ['#0A1220', '#04060C'], params: [],
};
if (input.endsWith('.json')) {
  const doc = JSON.parse(readFileSync(input, 'utf8'));
  const shader = doc.shader ?? doc;
  const tokens = doc.theme?.colors ?? {};
  const colour = (c) => (c.startsWith('#') ? c : tokens[c] ?? '#FFFFFF');
  const name = String(shader.name ?? 'blob').toLowerCase();
  if (name === 'custom') body = shader.source;
  else if (name === 'video') throw new Error('a video scene has nothing to bake');
  else {
    const file = join(assets, `${name}.frag`);
    if (!existsSync(file)) throw new Error(`no scene file for "${name}" (${file})`);
    body = readFileSync(file, 'utf8');
    preamble = false; // bundled scenes declare their own uniforms
  }
  cfg = {
    ...cfg,
    ...Object.fromEntries(['speed', 'softness', 'deformation', 'intensity'].filter((k) => shader[k] != null).map((k) => [k, shader[k]])),
    colors: (shader.colors ?? cfg.colors).map(colour),
    background: (shader.background ?? cfg.background).map(colour),
    params: shader.params ?? [],
  };
} else {
  body = readFileSync(input, 'utf8');
}
if (opt('colors')) cfg.colors = list(opt('colors'));
if (opt('bg')) cfg.background = list(opt('bg'));
if (opt('params')) cfg.params = list(opt('params')).map(Number);
for (const k of ['softness', 'deformation', 'intensity', 'speed']) if (opt(k) != null) cfg[k] = num(k);

const seconds = num('seconds', 10);
const fps = num('fps', 30);
const W = num('width', 1920);
const H = num('height', 1080);
const ss = Math.max(1, Math.min(4, Math.round(num('ss', 1))));
const cross = Math.min(num('crossfade', 0), seconds / 2);
const start = num('start', 0);
const samples = Math.max(1, Math.min(32, Math.round(num('samples', 1))));
const shutter = Math.max(0, Math.min(1, num('shutter', 0.5)));
const still = opt('still');
const total = still != null ? 1 : Math.round(seconds * fps);
const crossFrames = Math.round(cross * fps);

const common = readFileSync(join(assets, 'common.glsl'), 'utf8');
const vert = `${common}\n${readFileSync(join(assets, 'blob.vert'), 'utf8')}`;
const frag = `${common}\n${preamble ? readFileSync(join(assets, 'custom_preamble.glsl'), 'utf8') + '\n#line 1\n' : ''}${body}`;

// ---- Chrome ----------------------------------------------------------------------------------
const chrome = process.env.CHROME_PATH
  || ['/usr/bin/google-chrome', '/usr/bin/chromium', '/usr/bin/chromium-browser',
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe'].find(existsSync);
if (!chrome) throw new Error('Chrome or Chromium not found; set CHROME_PATH');
const browser = await chromium.launch({
  executablePath: chrome,
  headless: true,
  args: ['--use-gl=angle', '--use-angle=gl', '--ignore-gpu-blocklist', '--enable-unsafe-swiftshader',
    '--disable-gpu-vsync', '--disable-frame-rate-limit'],
});
const page = await browser.newPage({ viewport: { width: 64, height: 64 } });
page.on('console', (m) => console.error('[page]', m.text()));
await page.setContent('<canvas id=c></canvas>');

const rw = W * ss;
const rh = H * ss;
const setup = await page.evaluate(({ vert, frag, rw, rh, cfg, loop, W, H, ss }) => {
  const c = document.getElementById('c');
  c.width = rw; c.height = rh;
  const gl = c.getContext('webgl', { preserveDrawingBuffer: true, antialias: false });
  const shader = (type, src) => {
    const o = gl.createShader(type); gl.shaderSource(o, src); gl.compileShader(o);
    if (!gl.getShaderParameter(o, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(o));
    return o;
  };
  const p = gl.createProgram();
  gl.attachShader(p, shader(gl.VERTEX_SHADER, vert));
  gl.attachShader(p, shader(gl.FRAGMENT_SHADER, frag));
  gl.bindAttribLocation(p, 0, 'aPos');
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
  gl.useProgram(p);
  const buf = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, buf);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);
  const rgb = (h) => [1, 3, 5].map((i) => parseInt(h.replace('#', '').slice(i - 1, i + 1), 16) / 255);
  const u = (n) => gl.getUniformLocation(p, n);
  const f1 = (n, v) => gl.uniform1f(u(n), v);
  const f3 = (n, h) => gl.uniform3fv(u(n), rgb(h));
  f1('uLoop', loop); f1('uIntro', 1); f1('uAspect', W / H);
  f1('uSoftness', cfg.softness); f1('uDeformation', cfg.deformation); f1('uIntensity', cfg.intensity);
  gl.uniform2f(u('uFocus'), 0, 0);
  ['uColA1', 'uColA2', 'uColB1', 'uColB2', 'uHighlight'].forEach((n, i) => f3(n, cfg.colors[i]));
  f3('uBgTop', cfg.background[0]); f3('uBgBottom', cfg.background[1]);
  for (let i = 0; i < 8; i++) f1(`uP${i}`, Number(cfg.params[i] ?? 0));
  const px = new Uint8Array(rw * rh * 4);
  const out = new Uint8Array(W * H * 4);
  window.__render = (t) => {
    f1('uTime', t);
    gl.viewport(0, 0, rw, rh); gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.readPixels(0, 0, rw, rh, gl.RGBA, gl.UNSIGNED_BYTE, px);
    return px;
  };
  // One render, box-filtered down to the output size with y flipped (GL rows start at the bottom).
  const acc = new Float32Array(W * H * 3);
  const sample = (t, weight) => {
    const a = window.__render(t);
    for (let y = 0; y < H; y++) {
      for (let x = 0; x < W; x++) {
        let r = 0, g = 0, b = 0;
        for (let sy = 0; sy < ss; sy++) for (let sx = 0; sx < ss; sx++) {
          const i = (((H - 1 - y) * ss + sy) * rw + (x * ss + sx)) * 4;
          r += a[i]; g += a[i + 1]; b += a[i + 2];
        }
        const o = (y * W + x) * 3, n = ss * ss;
        acc[o] += (r / n) * weight; acc[o + 1] += (g / n) * weight; acc[o + 2] += (b / n) * weight;
      }
    }
  };
  // ts: sub-frame times for this frame; t2s/mix: the loop crossfade partner and the weight of ts.
  window.__frame = (ts, t2s, mix) => {
    acc.fill(0);
    const w1 = (t2s ? mix : 1) / ts.length;
    for (const t of ts) sample(t, w1);
    if (t2s) for (const t of t2s) sample(t, (1 - mix) / t2s.length);
    for (let i = 0; i < W * H; i++) {
      const o = i * 4, a = i * 3;
      out[o] = acc[a] + 0.5; out[o + 1] = acc[a + 1] + 0.5; out[o + 2] = acc[a + 2] + 0.5; out[o + 3] = 255;
    }
    let s = '';
    const chunk = 0x8000;
    for (let i = 0; i < out.length; i += chunk) s += String.fromCharCode.apply(null, out.subarray(i, i + chunk));
    return btoa(s);
  };
  return { renderer: gl.getParameter(gl.RENDERER), vendor: gl.getParameter(gl.VENDOR) };
}, { vert, frag, rw, rh, cfg, loop: seconds, W, H, ss }).catch((e) => {
  console.error(`shader error: ${e.message}`);
  process.exit(1);
});
console.error(`render ${rw}x${rh}${ss > 1 ? ` (${ss}x supersample to ${W}x${H})` : ''} on ${setup.renderer}`);

// ---- frames -> ffmpeg ------------------------------------------------------------------------
let encoder = null;
let proc = null;
if (still == null) {
  const enc = tvOutputArgs(fps, out, { encoder: opt('encoder') });
  encoder = enc.encoder;
  proc = spawn(ffmpegPath(), ['-hide_banner', '-loglevel', 'error', '-f', 'rawvideo', '-pix_fmt', 'rgba',
    '-s', `${W}x${H}`, '-r', String(fps), '-i', 'pipe:0', ...enc.args], { stdio: ['pipe', 'inherit', 'inherit'] });
  console.error(`encoding ${total} frames (${seconds}s @ ${fps} fps) with ${encoder}`);
}
const t0 = Date.now();
const timeAt = (f) => start + (f / fps) * cfg.speed;
// Sub-frame times centred on the frame, spread over the open shutter.
const subTimes = (f) => Array.from({ length: samples }, (_, k) =>
  timeAt(f) + (samples === 1 ? 0 : ((k + 0.5) / samples - 0.5) * (shutter / fps) * cfg.speed));
for (let f = 0; f < total; f++) {
  const t = still != null ? Number(still) : timeAt(f);
  // Crossfade: the first frames blend with the frames that would have followed the last one.
  const inFade = still == null && f < crossFrames;
  const ts = still != null ? [t] : subTimes(f);
  const b64 = await page.evaluate(([ts, t2s, mix]) => window.__frame(ts, t2s, mix),
    [ts, inFade ? subTimes(total + f) : null, inFade ? (crossFrames - f) / crossFrames : 1]);
  const buf = Buffer.from(b64, 'base64');
  if (still != null) {
    const { writeFileSync } = await import('node:fs');
    const ff = spawn(ffmpegPath(), ['-hide_banner', '-loglevel', 'error', '-f', 'rawvideo', '-pix_fmt', 'rgba',
      '-s', `${W}x${H}`, '-i', 'pipe:0', '-frames:v', '1', '-y', out], { stdio: ['pipe', 'inherit', 'inherit'] });
    ff.stdin.end(buf);
    await new Promise((r) => ff.on('close', r));
    break;
  }
  if (!proc.stdin.write(buf)) await new Promise((r) => proc.stdin.once('drain', r));
  if (f % 15 === 0) {
    const per = (Date.now() - t0) / (f + 1);
    console.error(`frame ${f + 1}/${total}  ${(per / 1000).toFixed(2)} s/frame  eta ${Math.round((per * (total - f - 1)) / 1000)} s`);
  }
}
if (proc) {
  proc.stdin.end();
  await new Promise((res, rej) => proc.on('close', (code) => (code === 0 ? res() : rej(new Error(`ffmpeg exited ${code}`)))));
}
await browser.close();
console.error(`wrote ${out}`);
