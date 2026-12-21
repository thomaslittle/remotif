import { createPortal } from 'react-dom';
import { useEffect, useRef, useState, type RefObject } from 'react';
import { Icon } from './Icon';
import { useTv } from '../lib/store';
import { messageOf } from '../lib/transport';
import { latencyLabel } from '../lib/format';
import { H264Preview, webCodecsAvailable, type H264Stats } from '../lib/h264';
import { Spinner } from './AsyncState';

/** Which path is actually carrying the picture right now. */
export type PreviewCodec = 'h264' | 'jpeg' | 'stills';

export interface PreviewFrameState {
  /** JPEG data URL for the still/JPEG paths. */
  src: string | null;
  /** Latest decoded H.264 frame; the preview canvases blit from it. */
  canvas: HTMLCanvasElement | null;
  /** Hard failure: nothing could be shown. */
  error: string | null;
  /** Why this is not live H.264 video (a graceful downgrade, not a failure). */
  note: string | null;
  capturedAt: number;
  mode: 'stream' | 'polling';
  codec: PreviewCodec;
  fps: number;
  /** Decode pipeline latency in milliseconds, measured from the first frame. */
  latencyMs: number;
  dropped: number;
  reload: () => void;
}

/**
 * Live preview. Preferred path: the bridge forwards the TV's scrcpy H.264 stream and
 * WebCodecs decodes it into a canvas. If this browser has no WebCodecs, the bridge has no
 * verified scrcpy server, or the stream stops, the hook falls back to the JPEG socket and
 * then to polling stills — and says which one it is. Every path stops when the tab hides.
 */
export function usePreview(active = true): PreviewFrameState {
  const { client } = useTv();
  const [src, setSrc] = useState<string | null>(null);
  const [canvas, setCanvas] = useState<HTMLCanvasElement | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [capturedAt, setCapturedAt] = useState(0);
  const [mode, setMode] = useState<'stream' | 'polling'>('stream');
  const [codec, setCodec] = useState<PreviewCodec>('stills');
  const [fps, setFps] = useState(0);
  const [latencyMs, setLatencyMs] = useState(0);
  const [dropped, setDropped] = useState(0);
  const [attempt, setAttempt] = useState(0);
  const [visible, setVisible] = useState(() => !document.hidden);

  useEffect(() => {
    const onChange = () => setVisible(!document.hidden);
    document.addEventListener('visibilitychange', onChange);
    return () => document.removeEventListener('visibilitychange', onChange);
  }, []);

  useEffect(() => {
    if (!active || !visible) return;
    let cancelled = false;
    let pollTimer = 0;
    let watchdog = 0;
    let failures = 0;
    let socket: WebSocket | null = null;
    let player: H264Preview | null = null;
    let currentUrl: string | null = null;
    let frames: number[] = [];
    let polling = false;
    let lastUrl: string | null = null;
    let stage: PreviewCodec = 'h264';

    const applyFrame = (blob: Blob) => {
      if (cancelled) return;
      const next = URL.createObjectURL(blob);
      setSrc(next);
      if (lastUrl) {
        const stale = lastUrl;
        window.setTimeout(() => URL.revokeObjectURL(stale), 2500);
      }
      lastUrl = next;
      currentUrl = next;
      setCapturedAt(Date.now());
      setError(null);
      failures = 0;
      const now = performance.now();
      frames = frames.filter((at) => now - at < 3000);
      frames.push(now);
      if (frames.length > 1) {
        const measured = ((frames.length - 1) * 1000) / (frames[frames.length - 1] - frames[0]);
        setFps(Math.round(measured * 10) / 10);
      }
    };

    const poll = async () => {
      if (cancelled || polling) return;
      polling = true;
      try {
        const next = await client.preview(960);
        if (cancelled) return;
        setSrc(next);
        if (lastUrl) {
          const stale = lastUrl;
          window.setTimeout(() => URL.revokeObjectURL(stale), 2500);
        }
        lastUrl = null;
        currentUrl = null;
        setCapturedAt(Date.now());
        setError(null);
        failures = 0;
      } catch (problem) {
        if (cancelled) return;
        failures += 1;
        setError(messageOf(problem));
      } finally {
        polling = false;
        if (!cancelled) {
          pollTimer = window.setTimeout(() => void poll(), failures > 0 ? 4000 : 1350);
        }
      }
    };

    /** Last resort: still frames over HTTP. Never labelled as live video. */
    const startStills = (reason: string | null) => {
      if (cancelled || pollTimer) return;
      stage = 'stills';
      setMode('polling');
      setCodec('stills');
      setFps(0);
      setLatencyMs(0);
      setCanvas(null);
      if (reason) setNote(reason);
      if (socket) {
        try {
          socket.close();
        } catch {
          // Already closed.
        }
        socket = null;
      }
      window.clearTimeout(watchdog);
      void poll();
    };

    /** JPEG frames from the bridge's ffmpeg transcode: live, but only a few fps. */
    const startJpeg = (reason: string | null) => {
      if (cancelled || socket) {
        if (reason) setNote(reason);
        return;
      }
      stage = 'jpeg';
      setMode('stream');
      setCodec('jpeg');
      setCanvas(null);
      setLatencyMs(0);
      if (reason) setNote(reason);
      const url = client.previewStreamUrl(720, 12, 'jpeg');
      if (!url) {
        startStills(reason);
        return;
      }
      try {
        socket = new WebSocket(url);
        socket.binaryType = 'blob';
        socket.onopen = () => {
          if (cancelled) return;
          setMode('stream');
          armWatchdog();
        };
        socket.onmessage = (event) => {
          if (cancelled) return;
          if (event.data instanceof Blob) {
            applyFrame(event.data);
            armWatchdog();
            return;
          }
          try {
            const message = JSON.parse(String(event.data)) as {
              type?: string;
              fps?: number;
              message?: string;
              fallback?: boolean;
            };
            if (message.type === 'frame' && message.fallback) {
              setMode('polling');
              setCodec('stills');
            }
            if (message.type === 'rate' && typeof message.fps === 'number') {
              setFps(Math.round(message.fps * 10) / 10);
            }
            if (message.type === 'warning' && message.message) {
              setNote(message.message);
            }
          } catch {
            // Metadata is optional.
          }
        };
        socket.onerror = () => startStills(null);
        socket.onclose = () => {
          socket = null;
          if (!cancelled) startStills(null);
        };
      } catch {
        startStills(null);
      }
    };

    const armWatchdog = () => {
      window.clearTimeout(watchdog);
      watchdog = window.setTimeout(() => {
        if (stage === 'jpeg') startStills('The live stream went quiet. Using still frames.');
      }, 5000);
    };

    /** Preferred: H.264 access units decoded locally with WebCodecs. */
    const startH264 = () => {
      if (!webCodecsAvailable()) {
        startJpeg(null);
        return;
      }
      const url = client.previewStreamUrl(960, 60, 'h264');
      if (!url) {
        startJpeg(null);
        return;
      }
      const next = new H264Preview({
        onReady: () => {
          if (cancelled) return;
          stage = 'h264';
          setMode('stream');
          setCodec('h264');
        },
        onStats: (stats: H264Stats) => {
          if (cancelled) return;
          setFps(stats.fps);
          setLatencyMs(stats.latencyMs);
          setDropped(stats.dropped);
          setCapturedAt(Date.now());
        },
        onGeometry: () => undefined,
        onWarning: (message) => {
          if (!cancelled) setNote(message);
        },
        onFailure: (reason) => {
          if (cancelled) return;
          player = null;
          startJpeg(reason);
        },
        onUnavailable: (reason) => {
          if (cancelled) return;
          player = null;
          startJpeg(reason);
        },
      });
      player = next;
      setCanvas(next.canvas);
      next.start(url);
    };

    startH264();

    return () => {
      cancelled = true;
      window.clearTimeout(pollTimer);
      window.clearTimeout(watchdog);
      player?.stop();
      player = null;
      if (socket) {
        try {
          socket.close();
        } catch {
          // Already closed.
        }
        socket = null;
      }
      if (currentUrl?.startsWith('blob:')) URL.revokeObjectURL(currentUrl);
      setCanvas(null);
    };
  }, [active, visible, client, attempt]);

  return {
    src,
    canvas,
    error,
    note,
    capturedAt,
    mode,
    codec,
    fps,
    latencyMs,
    dropped,
    reload: () => setAttempt((value) => value + 1),
  };
}

/**
 * Blit the shared decoded frame into a canvas this component owns. Two previews can be
 * mounted at once (the card and the expanded overlay), so each keeps its own canvas and
 * draws from the single decoder output.
 */
export function useFrameCanvas(
  source: HTMLCanvasElement | null,
  live: boolean,
): RefObject<HTMLCanvasElement | null> {
  const ref = useRef<HTMLCanvasElement | null>(null);
  useEffect(() => {
    if (!live || !source) return;
    let raf = 0;
    const draw = () => {
      const target = ref.current;
      if (target && source.width && source.height) {
        if (target.width !== source.width || target.height !== source.height) {
          target.width = source.width;
          target.height = source.height;
        }
        const context = target.getContext('2d', { alpha: false });
        try {
          context?.drawImage(source, 0, 0);
        } catch {
          // A frame that cannot be drawn keeps the previous picture.
        }
      }
      raf = window.requestAnimationFrame(draw);
    };
    raf = window.requestAnimationFrame(draw);
    return () => window.cancelAnimationFrame(raf);
  }, [source, live]);
  return ref;
}

/** The picture itself: decoded H.264 on a canvas, or a JPEG still in an image. */
function PreviewMedia({
  frame,
  tvName,
}: {
  frame: PreviewFrameState;
  tvName: string;
}) {
  const canvasRef = useFrameCanvas(frame.canvas, frame.codec === 'h264');
  if (frame.codec === 'h264' && frame.canvas) {
    return (
      <canvas
        ref={canvasRef}
        className="preview-canvas"
        role="img"
        aria-label={`Live preview of ${tvName}`}
      />
    );
  }
  if (frame.src) {
    return <img src={frame.src} alt={`Live preview of ${tvName}`} draggable={false} />;
  }
  return <span className="preview-skeleton" aria-hidden="true" />;
}

/** Honest label for whichever path is live. */
function streamLabel(frame: PreviewFrameState, demo: boolean): string {
  if (demo) return 'Demo frame';
  if (frame.codec === 'h264' && frame.fps > 0) {
    return `${frame.fps.toFixed(0)} fps · ${frame.latencyMs} ms`;
  }
  if (frame.mode === 'stream' && frame.fps > 0) {
    return `${frame.fps.toFixed(1)} fps · ${latencyLabel(frame.capturedAt)}`;
  }
  const age = latencyLabel(frame.capturedAt);
  if (frame.mode === 'polling') {
    return frame.capturedAt ? `Updated ${age === 'Live' ? 'just now' : age}` : 'Waiting for picture…';
  }
  return frame.capturedAt ? `Updated ${age === 'Live' ? 'just now' : age}` : 'Waiting for picture…';
}

function pathNote(frame: PreviewFrameState): string {
  if (frame.note) return frame.note;
  if (frame.codec === 'h264') {
    return 'H.264 from the TV, decoded on this phone with WebCodecs. Frames are dropped rather than queued, so motion stays live; the milliseconds figure is the measured delay from a frame arriving to it being drawn. Protected apps may show black.';
  }
  if (frame.codec === 'jpeg') {
    return 'JPEG frames over the local WebSocket. This browser or bridge has no live H.264 path, so it is slower. Protected apps may show black.';
  }
  return 'Still frames over HTTP. Live video was unavailable. Protected apps may show black.';
}

export function PreviewCard({
  frame,
  tvName,
  demo,
  onExpand,
}: {
  frame: PreviewFrameState;
  tvName: string;
  demo: boolean;
  onExpand: () => void;
}) {
  const failedWithoutFrame = Boolean(frame.error && !frame.src && !frame.canvas);
  return (
    <div className="preview-shell">

      <button
        type="button"
        className={`preview ${failedWithoutFrame ? 'is-failed' : ''}`}
        aria-label={failedWithoutFrame ? 'Retry the TV preview' : 'Open the TV preview'}
        onClick={() => (failedWithoutFrame ? frame.reload() : onExpand())}
      >
        <span className="preview-media">
          <PreviewMedia frame={frame} tvName={tvName} />
          <span className="preview-shade" aria-hidden="true" />
          {failedWithoutFrame && (
            <span className="preview-failure">
              <Icon name="alert" size={22} />
              <span>{frame.error}</span>
              <em>Tap to retry</em>
            </span>
          )}
          <span className="preview-bottom">
            <span className="preview-caption sr-only">
              <strong>{tvName}</strong>
            </span>
            <span className="preview-expand" aria-hidden="true">
              <Icon name="eye" size={18} />
            </span>
          </span>
        </span>
      </button>
      <div className="preview-status">
        <span className={`live-pill ${demo ? 'is-demo' : ''}`}>
          <i aria-hidden="true" />
          {demo ? 'Demo frame · stored image' : frame.mode === 'stream' ? 'Live stream' : 'TV picture'}
        </span>
        {!demo && <span className="preview-latency">{streamLabel(frame, demo)}</span>}
      </div>
    </div>
  );
}

/**
 * The TV's own picture for compact placements (the Designs "On your TV" card).
 * It streams when H.264 is available and falls back to JPEG/stills, exactly like
 * the Home preview, and stops entirely while the card is off-screen or hidden.
 * It never draws a synthetic reconstruction of the design.
 */
export function LiveTvThumb({
  active = true,
  className,
}: {
  active?: boolean;
  className?: string;
}) {
  const host = useRef<HTMLDivElement | null>(null);
  const [onScreen, setOnScreen] = useState(true);

  useEffect(() => {
    const node = host.current;
    if (!node || typeof IntersectionObserver === 'undefined') return;
    const observer = new IntersectionObserver(
      (entries) => setOnScreen(entries.some((entry) => entry.isIntersecting)),
      { threshold: 0.15 },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  return (
    <div ref={host} className={className}>
      <LiveTvThumbInner active={active && onScreen} />
    </div>
  );
}

function LiveTvThumbInner({ active }: { active: boolean }) {
  const frame = usePreview(active);
  const live = frame.codec === 'h264' && frame.fps > 0;
  const picture = Boolean(frame.src || frame.canvas);
  const age = latencyLabel(frame.capturedAt);
  return (
    <span className={`tv-live-thumb ${picture ? 'has-picture' : ''}`}>
      <span className="tv-live-media">
      {picture ? (
        <PreviewMedia frame={frame} tvName="the TV" />
      ) : frame.error ? (
        <span className="tv-live-error" role="status">
          <Icon name="alert" size={18} />
          <span>{frame.error}</span>
          <button type="button" onClick={() => frame.reload()}>
            Try again
          </button>
        </span>
      ) : (
        <span className="tv-live-waiting" role="status">
          <Spinner size={18} /> Waiting for the TV's picture…
        </span>
      )}
      </span>
      <span className="tv-live-caption">
        <i aria-hidden="true" />
        {picture
          ? live
            ? `Live picture · ${Math.round(frame.fps)} fps`
            : `TV picture · ${age === 'Live' ? 'just now' : age}`
          : frame.error
            ? 'No picture from the TV'
            : 'Connecting to the TV…'}
      </span>
    </span>
  );
}

export function PreviewOverlay({
  frame,
  tvName,
  demo,
  onClose,
}: {
  frame: PreviewFrameState;
  tvName: string;
  demo: boolean;
  onClose: () => void;
}) {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose();
    };
    document.addEventListener('keydown', onKey);
    const previous = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    return () => {
      document.removeEventListener('keydown', onKey);
      document.body.style.overflow = previous;
    };
  }, [onClose]);

  const missing = !frame.src && !frame.canvas;
  // Portalled to the body: the app chrome and tab bar are siblings of the screen
  // container, so an overlay inside it would paint underneath them.
  return createPortal(
    <div className="preview-full" role="dialog" aria-modal="true" aria-label="TV preview">
      <header className="preview-full-head">
        <div>
          <span className={`live-pill ${demo ? 'is-demo' : ''}`}>
            <i aria-hidden="true" />
            {demo
              ? 'Demo preview'
              : frame.codec === 'h264'
                ? 'Live stream'
                : frame.mode === 'stream'
                  ? 'Live stream'
                  : 'Live preview'}
          </span>
          <strong>{tvName}</strong>
        </div>
        <button type="button" className="icon-button is-light" aria-label="Close preview" onClick={onClose}>
          <Icon name="x" size={22} />
        </button>
      </header>
      <div className="preview-full-stage">

        {missing ? (
          <div className="preview-full-missing">
            <Icon name="tv" size={38} />
            <p>{frame.error ?? 'Waiting for the first frame…'}</p>
          </div>
        ) : (
          <PreviewMedia frame={frame} tvName={tvName} />
        )}
      </div>
      <footer className="preview-full-foot">
        <span>{streamLabel(frame, demo)}</span>
        <p>{pathNote(frame)}</p>
      </footer>
    </div>,
    document.body,
  );
}
