#!/usr/bin/env node
// Re-encode any video (fframes, HyperFrames, Blender, After Effects, screen capture, ffmpeg
// filters) into the profile the TV's hardware decoder plays smoothly as a looping background.
//
//   node tv-encode.mjs --in render.mov --out loop.mp4 [options]
//
//   --fps 30            output frame rate (30 or 60)
//   --crossfade 1.5     blend the last N seconds into the start so a non-looping clip loops
//   --trim 12           keep only the first N seconds (before the crossfade)
//   --fit cover|contain how a non-16:9 source fills 1920x1080 (default cover)
//   --quality 17        quality number, lower is better (14-30); 24-28 makes a small bundled loop
//   --max-mbps 28       bitrate ceiling in Mbit/s (a 16 s loop at 8 is about 16 MB)
//   --encoder name      force an ffmpeg encoder
// Output: H.264 High level 4.1, yuv420p, silent, 1920x1080, a keyframe every two seconds.
import { spawnSync } from 'node:child_process';
import { ffmpegPath, tvOutputArgs } from './encode.mjs';

const argv = process.argv.slice(2);
const opt = (n, d) => { const i = argv.indexOf(`--${n}`); return i < 0 ? d : argv[i + 1]; };
const input = opt('in');
const out = opt('out');
if (!input || !out) {
  console.error('usage: node tv-encode.mjs --in <video> --out <loop.mp4> [--fps 30] [--crossfade 1.5] [--trim 12] [--fit cover|contain] [--encoder name]');
  process.exit(2);
}
const fps = Number(opt('fps', 30));
const cross = Number(opt('crossfade', 0));
const trim = opt('trim') ? Number(opt('trim')) : null;
const fit = opt('fit', 'cover');

const probe = spawnSync('ffprobe', ['-v', 'error', '-show_entries', 'format=duration', '-of', 'csv=p=0', input], { encoding: 'utf8' });
let duration = Number(probe.stdout);
if (!Number.isFinite(duration) || duration <= 0) {
  console.error(`cannot read ${input} (is ffprobe installed and the file a video?)`);
  process.exit(1);
}
if (trim) duration = Math.min(duration, trim);

const scale = fit === 'contain'
  ? 'scale=1920:1080:force_original_aspect_ratio=decrease,pad=1920:1080:(ow-iw)/2:(oh-ih)/2:color=black'
  : 'scale=1920:1080:force_original_aspect_ratio=increase,crop=1920:1080';
const base = `${scale},fps=${fps},format=yuv420p`;
const enc = tvOutputArgs(fps, out, { encoder: opt('encoder'), quality: Number(opt('quality', 17)), maxMbps: Number(opt('max-mbps', 28)) });
let filter;
let args;
if (cross > 0) {
  // Output length is duration - cross: the last `cross` seconds fade into the first.
  const keep = duration - cross;
  if (keep < 1) { console.error('the clip is too short for that crossfade'); process.exit(1); }
  // The tail fades into the head, so the last frame leads straight into the first on loop.
  filter = `[0:v]${base},split=3[h][m][t];` +
    `[h]trim=0:${cross},setpts=PTS-STARTPTS[head];` +
    `[m]trim=${cross}:${keep},setpts=PTS-STARTPTS[mid];` +
    `[t]trim=${keep}:${duration},setpts=PTS-STARTPTS[tail];` +
    `[tail][head]xfade=transition=fade:duration=${cross}:offset=0[blend];` +
    `[blend][mid]concat=n=2:v=1[v]`;
  args = ['-i', input, '-t', String(duration), '-filter_complex', filter, '-map', '[v]'];
} else {
  args = ['-i', input, '-t', String(duration), '-vf', base];
}
const vaapi = enc.encoder === 'h264_vaapi';
if (vaapi && cross === 0) args = ['-i', input, '-t', String(duration)];
console.error(`encoding with ${enc.encoder}${cross > 0 ? `, crossfading ${cross}s into the start` : ''}`);
const r = spawnSync(ffmpegPath(), ['-hide_banner', '-loglevel', 'error', ...args, ...enc.args], { stdio: 'inherit' });
if (r.status !== 0) process.exit(r.status ?? 1);
const p = spawnSync('ffprobe', ['-v', 'error', '-show_entries', 'stream=codec_name,profile,level,width,height,r_frame_rate,pix_fmt,duration', '-of', 'default=nw=1', out], { encoding: 'utf8' });
console.error(p.stdout.trim().replace(/\n/g, '  '));
console.error(`wrote ${out}`);
