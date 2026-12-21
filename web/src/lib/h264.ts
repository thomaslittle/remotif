// Live H.264 preview: the bridge forwards the TV's scrcpy H.264 access units over one
// WebSocket and this module decodes them with WebCodecs straight into a canvas.
//
// Wire format (16-byte header, then Annex B payload):
//   [kind u8][flags u8][reserved u16][pts u64 big-endian][length u32 big-endian][payload]
// kind 0 = codec config (SPS/PPS), kind 1 = access unit, flags bit 0 = key frame.
//
// Nothing is buffered for later: when the phone falls behind, delta frames are dropped so
// the picture stays live. A decoder needs a config and a key frame first, which is why the
// bridge replays its cached config to every new socket.

export interface H264Stats {
  /** Decoded frames per second over the last second. */
  fps: number;
  /** Time from the TV's capture timestamp to this frame being drawn, relative to the
   *  first decoded frame of the session. */
  latencyMs: number;
  dropped: number;
  width: number;
  height: number;
  keyframes: number;
}

export interface H264Callbacks {
  onStats: (stats: H264Stats) => void;
  /** The stream ended and cannot continue: fall back to stills. `null` means no error
   *  worth showing (for example a clean close after a working picture). */
  onFailure: (reason: string | null) => void;
  /** The bridge says H.264 is unavailable: fall back honestly. */
  onUnavailable: (reason: string) => void;
  /** Non-fatal note (for example, the TV has not sent a frame yet). */
  onWarning: (message: string) => void;
  onReady: () => void;
  onGeometry: (width: number, height: number) => void;
}

export function webCodecsAvailable(): boolean {
  return typeof window !== 'undefined' && typeof window.VideoDecoder === 'function';
}

const HEADER = 16;

/** Minimal Annex B scan: the first NAL's type and the SPS payload if present. */
function firstNal(data: Uint8Array): { type: number; at: number; end: number } | null {
  for (let i = 0; i + 3 < data.length; i += 1) {
    if (data[i] === 0 && data[i + 1] === 0 && data[i + 2] === 1) {
      return { type: data[i + 3] & 0x1f, at: i + 3, end: nextStart(data, i + 4) };
    }
  }
  return null;
}

function nextStart(data: Uint8Array, from: number): number {
  for (let i = from; i + 3 < data.length; i += 1) {
    if (data[i] === 0 && data[i + 1] === 0 && data[i + 2] === 1) return i;
  }
  return data.length;
}

/**
 * Build an `avc1.PPCCLL` codec string from the SPS bytes. WebCodecs needs the exact
 * profile/level of the stream; the encoder's own bytes are the source of truth.
 */
export function codecStringFromAnnexB(data: Uint8Array): string | null {
  const nal = firstNal(data);
  if (!nal || nal.type !== 7) return null;
  const sps = data.subarray(nal.at, nal.end);
  if (sps.length < 4) return null;
  const hex = (value: number) => value.toString(16).padStart(2, '0');
  return `avc1.${hex(sps[1])}${hex(sps[2])}${hex(sps[3])}`;
}

export class H264Preview {
  /** Latest decoded frame, for the preview canvases and the ambient glow. */
  readonly canvas: HTMLCanvasElement;
  private readonly options: H264Callbacks;
  private socket: WebSocket | null = null;
  private decoder: VideoDecoder | null = null;
  private codec: string | null = null;
  private config: Uint8Array | null = null;
  private needsConfigInBand = false;
  private readonly checked = new Set<string>();
  private sawKey = false;
  private stopped = false;
  private failed = false;
  private chunkFailures = 0;
  private lastPts = 0;
  private frames: number[] = [];
  private dropped = 0;
  private keyframes = 0;
  private lastStats = 0;
  private watchdog = 0;
  private context: CanvasRenderingContext2D | null = null;
  private decoded = 0;

  constructor(options: H264Callbacks) {
    this.options = options;
    this.canvas = document.createElement('canvas');
    this.canvas.width = 1280;
    this.canvas.height = 720;
  }

  start(url: string): void {
    if (this.stopped) return;
    const socket = new WebSocket(url);
    socket.binaryType = 'arraybuffer';
    this.socket = socket;
    this.armWatchdog('The live video stream never started.');
    socket.onmessage = (event) => {
      if (this.stopped) return;
      if (typeof event.data === 'string') {
        this.handleText(event.data);
        return;
      }
      if (event.data instanceof ArrayBuffer) this.handleBinary(event.data);
    };
    socket.onerror = () => this.fail('The live video socket failed.');
    socket.onclose = () => {
      // A close after a working picture is a normal end: fall back without an error.
      if (!this.stopped) this.fail(this.decoded > 0 ? null : 'The live video socket closed.');
    };
  }

  stop(): void {
    this.stopped = true;
    window.clearTimeout(this.watchdog);
    const socket = this.socket;
    this.socket = null;
    if (socket) {
      socket.onclose = null;
      socket.onerror = null;
      socket.onmessage = null;
      try {
        socket.close();
      } catch {
        // Already closed.
      }
    }
    this.closeDecoder();
  }

  private handleText(raw: string): void {
    let message: {
      type?: string;
      format?: string;
      reason?: string;
      message?: string;
      fps?: number;
      width?: number;
      height?: number;
    };
    try {
      message = JSON.parse(raw);
    } catch {
      return;
    }
    if (message.type === 'unavailable') {
      this.fail(message.reason ?? 'Live video is unavailable.', true);
      return;
    }
    if (message.type === 'hello') {
      if (message.format !== 'h264') {
        this.fail('The bridge did not offer an H.264 stream.', true);
        return;
      }
      this.options.onReady();
      return;
    }
    if (message.type === 'warning' && message.message) {
      this.options.onWarning(message.message);
      return;
    }
    if (message.type === 'rate') {
      // The bridge's own count is authoritative for what left the TV.
      this.publishStats();
    }
  }

  private handleBinary(data: ArrayBuffer): void {
    if (data.byteLength < HEADER) return;
    const view = new DataView(data);
    const kind = view.getUint8(0);
    const flags = view.getUint8(1);
    const pts = Number(view.getBigUint64(4, false));
    const length = view.getUint32(12, false);
    if (length === 0 || HEADER + length > data.byteLength) return;
    const payload = new Uint8Array(data, HEADER, length);
    this.armWatchdog('The TV stopped sending video.');

    if (kind === 0) {
      const codec = codecStringFromAnnexB(payload) ?? this.codec;
      if (!codec) return;
      const changed = !this.config || !sameBytes(this.config, payload) || codec !== this.codec;
      this.config = payload.slice();
      this.codec = codec;
      // SPS/PPS must ride in front of the next key frame: a config-only chunk is not a
      // decodable frame, and some decoders reject it outright.
      this.needsConfigInBand = true;
      if (changed) this.reconfigure(codec);
      return;
    }
    if (kind !== 1) return;
    const key = (flags & 1) === 1;
    if (!this.codec) return;
    if (!this.sawKey) {
      if (!key) return;
      this.sawKey = true;
    } else if (!key && this.decodeQueue() > 3) {
      // Behind: skip this delta frame rather than queue it.
      this.dropped += 1;
      return;
    }
    if (key) this.keyframes += 1;
    if (this.needsConfigInBand && this.config) {
      const merged = new Uint8Array(this.config.length + payload.length);
      merged.set(this.config, 0);
      merged.set(payload, this.config.length);
      this.needsConfigInBand = false;
      this.decodeChunk('key', pts, merged);
      return;
    }
    this.decodeChunk(key ? 'key' : 'delta', pts, payload);
  }

  private decodeQueue(): number {
    return this.decoder?.decodeQueueSize ?? 0;
  }

  private reconfigure(codec: string): void {
    this.closeDecoder();
    this.ensureSupported(codec);
    const width = this.canvas.width;
    const height = this.canvas.height;
    this.decoder = new VideoDecoder({
      output: (frame) => this.draw(frame),
      error: (error) => {
        // A decoder-level error is recoverable while we still know the codec: reset and
        // wait for the next key frame instead of dropping the whole live path.
        console.warn('[preview] decoder error', error);
        this.chunkFailures += 1;
        if (this.chunkFailures > 6) {
          this.fail('This phone could not decode the TV video.');
          return;
        }
        this.recover();
      },
    });
    try {
      this.decoder.configure({
        codec,
        optimizeForLatency: true,
        hardwareAcceleration: 'prefer-hardware',
        codedWidth: width,
        codedHeight: height,
      });
    } catch (error) {
      console.warn('[preview] configure failed', codec, error);
      this.fail('This phone cannot decode the TV video format.');
    }
    this.sawKey = false;
  }

  /** Ask the browser once per codec whether it can decode this stream at all. */
  private ensureSupported(codec: string): void {
    if (this.checked.has(codec)) return;
    this.checked.add(codec);
    void VideoDecoder.isConfigSupported({
      codec,
      optimizeForLatency: true,
      hardwareAcceleration: 'prefer-hardware',
    })
      .then((support) => {
        if (!support.supported) this.fail('This browser cannot decode H.264 video.', true);
      })
      .catch(() => this.fail('This browser cannot check H.264 support.', true));
  }

  private decodeChunk(type: 'key' | 'delta', pts: number, payload: Uint8Array): void {
    const decoder = this.decoder;
    if (!decoder || decoder.state !== 'configured') return;
    const timestamp = pts > 0 ? pts : this.lastPts + 1000;
    if (pts > 0) this.lastPts = pts;
    if (this.arrivals.size > 120) this.arrivals.clear();
    this.arrivals.set(timestamp, performance.now());
    try {
      decoder.decode(
        new EncodedVideoChunk({ type, timestamp, duration: 0, data: payload.slice() }),
      );
    } catch (error) {
      // One unusable access unit must not end the stream: drop it and wait for the next
      // key frame, which arrives within a second.
      console.warn('[preview] chunk rejected', error);
      this.chunkFailures += 1;
      this.recover();
      if (this.chunkFailures > 8) this.fail('This phone could not decode the TV video.');
    }
  }

  /** Drop decoder state and wait for the next key frame with in-band SPS/PPS. */
  private recover(): void {
    const codec = this.codec;
    if (!codec) return;
    this.reconfigure(codec);
    this.needsConfigInBand = true;
  }

  private draw(frame: VideoFrame): void {
    if (this.stopped) {
      frame.close();
      return;
    }
    const width = frame.displayWidth || frame.codedWidth;
    const height = frame.displayHeight || frame.codedHeight;
    if (width && height && (this.canvas.width !== width || this.canvas.height !== height)) {
      this.canvas.width = width;
      this.canvas.height = height;
      this.context = null;
      this.options.onGeometry(width, height);
    }
    if (!this.context) {
      this.context = this.canvas.getContext('2d', { alpha: false, desynchronized: true });
    }
    if (this.context) {
      try {
        this.context.drawImage(frame, 0, 0, this.canvas.width, this.canvas.height);
      } catch {
        // A frame that cannot be drawn keeps the previous picture.
      }
    }
    const now = performance.now();
    // Real client-side delay: from this access unit arriving to it being on screen.
    const arrival = this.arrivals.get(Number(frame.timestamp));
    if (arrival !== undefined) {
      this.arrivals.delete(Number(frame.timestamp));
      this.delays.push(now - arrival);
      if (this.delays.length > 90) this.delays.shift();
      const sorted = this.delays.slice().sort((a, b) => a - b);
      this.lastLatency = sorted[Math.floor(sorted.length / 2)];
    }
    frame.close();
    this.decoded += 1;
    this.chunkFailures = 0;
    this.frames = this.frames.filter((at) => now - at < 1000);
    this.frames.push(now);
    if (now - this.lastStats >= 500) this.publishStats();
  }

  private lastLatency = 0;
  private readonly arrivals = new Map<number, number>();
  private readonly delays: number[] = [];

  private publishStats(): void {
    const now = performance.now();
    this.lastStats = now;
    const recent = this.frames.filter((at) => now - at < 1000);
    this.options.onStats({
      fps: recent.length,
      latencyMs: Math.round(this.lastLatency),
      dropped: this.dropped,
      width: this.canvas.width,
      height: this.canvas.height,
      keyframes: this.keyframes,
    });
  }

  private armWatchdog(reason: string): void {
    window.clearTimeout(this.watchdog);
    this.watchdog = window.setTimeout(() => {
      if (this.decoded === 0) this.fail(reason);
    }, 6000);
  }

  private closeDecoder(): void {
    const decoder = this.decoder;
    this.decoder = null;
    if (decoder && decoder.state !== 'closed') {
      try {
        decoder.close();
      } catch {
        // Already closed.
      }
    }
  }

  private fail(reason: string | null, unavailable = false): void {
    if (this.stopped || this.failed) return;
    this.failed = true;
    this.stop();
    if (unavailable) this.options.onUnavailable(reason ?? 'Live video is unavailable.');
    else this.options.onFailure(reason);
  }
}

function sameBytes(a: Uint8Array, b: Uint8Array): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i += 1) if (a[i] !== b[i]) return false;
  return true;
}
