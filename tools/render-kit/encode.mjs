// TV-ready H.264: High profile level 4.1, yuv420p, silent, 1080p, closed GOP of two seconds so the
// loop point is a keyframe, faststart. The encoder is whatever this machine has, best first.
import { spawnSync } from 'node:child_process';

// Each encoder's quality arguments for a quality number (lower is better, about 14-30) and a
// bitrate ceiling in Mbit/s. The defaults suit a high-quality master; 24-28 gives a small bundled loop.
const PREFERENCE = [
  ['libx264', (q) => ['-preset', 'slow', '-crf', String(q)]],
  ['h264_nvenc', (q) => ['-preset', 'p7', '-tune', 'hq', '-rc', 'vbr', '-cq', String(q), '-b:v', '0']],
  ['h264_videotoolbox', (q) => ['-q:v', String(Math.max(1, Math.min(100, 100 - 2 * q)))]],
  ['h264_vaapi', (q) => ['-qp', String(q)]],
  ['h264_qsv', (q) => ['-global_quality', String(q)]],
  ['h264_amf', (q) => ['-quality', 'quality', '-rc', 'cqp', '-qp_i', String(q), '-qp_p', String(q)]],
  ['libopenh264', (q, mbps) => ['-b:v', `${Math.round(mbps * 0.8)}M`]],
];

export function ffmpegPath() {
  return process.env.FFMPEG || 'ffmpeg';
}

export function availableEncoders() {
  const r = spawnSync(ffmpegPath(), ['-hide_banner', '-encoders'], { encoding: 'utf8' });
  if (r.error) throw new Error(`ffmpeg not found (${r.error.message}). Install ffmpeg or set FFMPEG.`);
  return PREFERENCE.filter(([name]) => new RegExp(`\\s${name}\\s`).test(r.stdout));
}

/** Output arguments (after the inputs) for a TV-ready file of `fps` frames per second. */
export function tvOutputArgs(fps, out, { encoder, quality = 17, maxMbps = 28 } = {}) {
  const found = availableEncoders();
  const pick = encoder ? found.find(([n]) => n === encoder) : found[0];
  if (!pick) throw new Error(`no usable H.264 encoder (looked for ${PREFERENCE.map(([n]) => n).join(', ')})`);
  const [name, qualityArgs] = pick;
  const profile = name === 'libopenh264' ? [] : ['-profile:v', 'high', '-level', '4.1'];
  const vaapi = name === 'h264_vaapi';
  return {
    encoder: name,
    args: [
      ...(vaapi ? ['-vaapi_device', '/dev/dri/renderD128', '-vf', 'format=nv12,hwupload'] : ['-pix_fmt', 'yuv420p']),
      '-c:v', name, ...qualityArgs(quality, maxMbps), ...profile,
      '-maxrate', `${maxMbps}M`, '-bufsize', `${maxMbps * 2}M`,
      '-g', String(Math.round(fps * 2)), '-sc_threshold', '0',
      '-an', '-movflags', '+faststart', '-y', out,
    ],
  };
}
