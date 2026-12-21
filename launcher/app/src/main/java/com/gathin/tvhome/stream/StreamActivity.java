package com.gathin.tvhome.stream;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Color;
import android.graphics.Typeface;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaCodecList;
import android.media.MediaFormat;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.Process;
import android.os.SystemClock;
import android.util.Log;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.TextView;
import android.widget.Toast;

import com.gathin.tvhome.BuildConfig;
import java.io.File;
import java.io.FileInputStream;
import java.io.ByteArrayOutputStream;
import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.ByteBuffer;
import java.util.ArrayDeque;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;
import java.util.Locale;

/**
 * Fullscreen receiver for one PC monitor.
 *
 * Started by the PC over adb:
 * {@code am start -n <app>/com.gathin.tvhome.stream.StreamActivity --es host H --ei port P --es token T}.
 * The token is required; the activity never listens and never starts on its own.
 * MediaCodec decodes H.264 straight to a Surface. On API 30+ the decoder is
 * asked for low-latency mode; older TVs simply run without that hint.
 */
public final class StreamActivity extends Activity implements SurfaceHolder.Callback {
    private static final String TAG = "RemotifStream";
    private static final String H264 = "video/avc";
    private static final String HEVC = "video/hevc";

    private static final int CONNECT_TIMEOUT_MS = 3000;
    private static final int READ_TIMEOUT_MS = 3000;
    private static final int STATS_INTERVAL_MS = 1000;
    private static final int IDR_RETRY_MS = 500;
    private static final int MAX_DECODE_SAMPLES = 60;

    private final Handler main = new Handler(Looper.getMainLooper());

    private SurfaceView surfaceView;
    private TextView hud;
    private Surface surface;
    private volatile CountDownLatch surfaceSized;

    private volatile boolean running;
    private volatile Socket socket;
    private Thread worker;
    private final Runnable restartWhenStopped = this::startSession;

    private boolean localBenchmark;
    private boolean benchmarkRender = true;
    private String host = "";
    private int port;
    private String token = "";
    private String mime = H264;
    private int sourceWidth, sourceHeight, sourceFps;
    private int codecByte = StreamProtocol.CODEC_H264;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (!readIntent(getIntent())) {
            return;
        }

        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        WindowManager.LayoutParams windowParams = getWindow().getAttributes();
        windowParams.preferredRefreshRate = 60f;
        getWindow().setAttributes(windowParams);
        buildUi();
        surfaceView.getHolder().addCallback(this);
        hideSystemUi();
    }

    private boolean readIntent(Intent intent) {
        localBenchmark = BuildConfig.DEBUG && intent.getBooleanExtra("local_benchmark", false);
        benchmarkRender = intent.getBooleanExtra("benchmark_render", true);
        if (localBenchmark) return true;
        host = trim(intent.getStringExtra("host"));
        port = intent.getIntExtra("port", 0);
        token = trim(intent.getStringExtra("token"));
        if (host.isEmpty() || port <= 0 || port > 65535
                || token.length() < StreamProtocol.MIN_TOKEN_BYTES
                || token.length() > StreamProtocol.MAX_TOKEN_BYTES) {
            Toast.makeText(this, "Remotif screen needs host, port and a session token",
                    Toast.LENGTH_LONG).show();
            finish();
            return false;
        }
        return true;
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        stopSession();
        if (readIntent(intent) && surface != null && surface.isValid()) {
            startSession();
        }
    }

    private void buildUi() {
        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(Color.BLACK);
        surfaceView = new SurfaceView(this);
        root.addView(surfaceView, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT));

        hud = new TextView(this);
        hud.setTextColor(Color.WHITE);
        hud.setTextSize(14);
        hud.setTypeface(Typeface.MONOSPACE);
        hud.setPadding(24, 12, 24, 12);
        hud.setBackgroundColor(0x66000000);
        hud.setText("connecting");
        FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.TOP | Gravity.START);
        params.setMargins(24, 24, 24, 24);
        root.addView(hud, params);
        setContentView(root);
    }

    private static String trim(String value) {
        return value == null ? "" : value.trim();
    }

    private void hideSystemUi() {
        getWindow().getDecorView().setSystemUiVisibility(
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                        | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                        | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                        | View.SYSTEM_UI_FLAG_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
    }

    private void setHud(String text) {
        main.post(() -> {
            if (hud != null) {
                hud.setText(text);
            }
        });
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        surface = holder.getSurface();
        if (Build.VERSION.SDK_INT >= 30) {
            surface.setFrameRate(60f, Surface.FRAME_RATE_COMPATIBILITY_FIXED_SOURCE);
        }
        startSession();
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        CountDownLatch pending = surfaceSized;
        if (pending != null && width == sourceWidth && height == sourceHeight) pending.countDown();
    }

    private void sizeVideoSurface() throws IOException {
        CountDownLatch sized = new CountDownLatch(1);
        surfaceSized = sized;
        main.post(() -> {
            if (surfaceView.getHolder().getSurfaceFrame().width() == sourceWidth
                    && surfaceView.getHolder().getSurfaceFrame().height() == sourceHeight) {
                sized.countDown();
            } else {
                surfaceView.getHolder().setFixedSize(sourceWidth, sourceHeight);
            }
        });
        try {
            if (!sized.await(3, TimeUnit.SECONDS)) throw new IOException("video surface did not reach source size");
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
            throw new IOException("surface sizing interrupted", interrupted);
        } finally {
            surfaceSized = null;
        }
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        stopSession();
        surface = null;
    }

    @Override
    protected void onResume() {
        super.onResume();
        hideSystemUi();
        if (surface != null && surface.isValid()) {
            startSession();
        }
    }

    @Override
    protected void onPause() {
        // TV sleep, Home, or another app foregrounding stops the stream; there
        // is no background streaming.
        stopSession();
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        stopSession();
        super.onDestroy();
    }

    @Override
    public boolean onKeyDown(int keyCode, KeyEvent event) {
        if (keyCode == KeyEvent.KEYCODE_BACK) {
            stopSession();
            finish();
            return true;
        }
        return super.onKeyDown(keyCode, event);
    }

    private void startSession() {
        synchronized (this) {
            if (running || surface == null || !surface.isValid()) {
                return;
            }
            if (worker != null && worker.isAlive()) {
                main.removeCallbacks(restartWhenStopped);
                main.postDelayed(restartWhenStopped, 50);
                return;
            }
            running = true;
            setHud("connecting to " + host + ":" + port);
            worker = new Thread(this::runSession, "remotif-stream");
            worker.start();
        }
    }

    private void stopSession() {
        main.removeCallbacks(restartWhenStopped);
        Thread current;
        synchronized (this) {
            running = false;
            current = worker;
        }
        Socket open = socket;
        if (open != null) {
            try {
                open.close();
            } catch (IOException ignored) {
            }
        }
        if (current != null && current != Thread.currentThread()) {
            current.interrupt();
            try {
                current.join(1000);
            } catch (InterruptedException interrupted) {
                Thread.currentThread().interrupt();
            }
        }
        synchronized (this) {
            if (worker == current && (current == null || !current.isAlive())) worker = null;
        }
        setHud("stopped");
    }

    private void runSession() {
        if (localBenchmark) {
            try (DataInputStream in = new DataInputStream(new BufferedInputStream(
                    new FileInputStream(new File(getExternalFilesDir(null), "screen-benchmark.rmtv"))))) {
                StreamProtocol.HelloReply reply = StreamProtocol.readHelloReply(in);
                codecByte = reply.codec;
                sourceWidth = reply.width;
                sourceHeight = reply.height;
                sourceFps = reply.fps;
                mime = codecByte == StreamProtocol.CODEC_HEVC ? HEVC : H264;
                decodeLoop(in, new DataOutputStream(new ByteArrayOutputStream()));
            } catch (IOException | RuntimeException error) {
                Log.i(TAG, "local benchmark ended: " + error.getMessage());
            } finally {
                running = false;
            }
            return;
        }
        Log.i(TAG, "stream session to " + host + ":" + port);
        try {
            Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_DISPLAY);
        } catch (RuntimeException ignored) {
        }
        int failures = 0;
        while (running) {
            try {
                connectAndDecode();
                failures = 0;
            } catch (FatalStreamException fatal) {
                running = false;
                Log.e(TAG, fatal.getMessage(), fatal);
                setHud(fatal.getMessage());
                finishLater();
                return;
            } catch (IOException | RuntimeException error) {
                if (!running) {
                    break;
                }
                failures++;
                if (failures >= 6) {
                    running = false;
                    Log.e(TAG, "giving up after " + failures + " attempts", error);
                    setHud("cannot reach the PC: " + error.getMessage());
                    finishLater();
                    return;
                } else {
                    Log.w(TAG, "stream interrupted: " + error.getMessage(), error);
                    setHud("reconnecting: " + error.getMessage());
                    sleep(500);
                }
            }
        }
        setHud("stopped");
    }

    /** Leave the receiver after showing why, unless a new session started. */
    private void finishLater() {
        main.postDelayed(() -> {
            if (!running && !isFinishing()) {
                finish();
            }
        }, 3000);
    }

    private void connectAndDecode() throws IOException {
        Socket connection = new Socket();
        try {
            connection.connect(new InetSocketAddress(host, port), CONNECT_TIMEOUT_MS);
            connection.setTcpNoDelay(true);
            connection.setSoTimeout(READ_TIMEOUT_MS);
            socket = connection;
            DataInputStream in = new DataInputStream(
                    new BufferedInputStream(connection.getInputStream()));
            DataOutputStream out = new DataOutputStream(
                    new BufferedOutputStream(connection.getOutputStream()));
            StreamProtocol.writeHello(out, token, displayWidth(), displayHeight(), 60);
            StreamProtocol.HelloReply reply = StreamProtocol.readHelloReply(in);
            if (reply.status != 0) {
                throw new FatalStreamException("the PC rejected this session (status " + reply.status + ")");
            }
            codecByte = reply.codec;
            sourceWidth = reply.width;
            sourceHeight = reply.height;
            sourceFps = reply.fps;
            mime = codecByte == StreamProtocol.CODEC_HEVC ? HEVC : H264;
            Log.i(TAG, "session codec " + mime);
            setHud("connected");
            decodeLoop(in, out);
        } finally {
            socket = null;
            try {
                connection.close();
            } catch (IOException ignored) {
            }
        }
    }

    private int displayWidth() {
        int width = getResources().getDisplayMetrics().widthPixels;
        return width > 0 ? width : 1920;
    }

    private int displayHeight() {
        int height = getResources().getDisplayMetrics().heightPixels;
        return height > 0 ? height : 1080;
    }

    /** Bounded FIFO: encoded reference frames must reach the decoder in order. */
    static final class FrameQueue {
        private final ArrayDeque<StreamProtocol.Frame> frames = new ArrayDeque<>();
        private boolean closed;

        synchronized void put(StreamProtocol.Frame next) throws InterruptedException {
            while (!closed && frames.size() >= 4) {
                wait();
            }
            if (!closed) {
                frames.addLast(next);
                notifyAll();
            }
        }

        synchronized StreamProtocol.Frame take() throws InterruptedException {
            while (frames.isEmpty() && !closed) {
                wait(250);
            }
            StreamProtocol.Frame next = frames.pollFirst();
            notifyAll();
            return next;
        }

        synchronized void close() {
            closed = true;
            notifyAll();
        }
    }

    private void decodeLoop(DataInputStream in, DataOutputStream out) throws IOException {
        long decodeStartedAt = SystemClock.elapsedRealtime();
        ConcurrentHashMap<Long, Long> arrivals = new ConcurrentHashMap<>();
        MediaCodec codec = null;
        TunnelClock tunnelClock = null;
        boolean configured = false;
        long videoBasePtsUs = 0;
        long freshKeyframeAfterUs = 0;
        boolean waitingForFreshKeyframe = false;
        boolean clockStarted = false;
        long lastStatsAt = SystemClock.elapsedRealtime();
        long lastIdrAt = 0;
        AtomicInteger framesSinceStats = new AtomicInteger();
        int queued = 0;
        AtomicInteger released = new AtomicInteger();
        AtomicBoolean draining = new AtomicBoolean(true);
        AtomicReference<RuntimeException> outputFailure = new AtomicReference<>();
        Thread outputWorker = null;
        long inputWaitNs = 0, submitNs = 0;
        ArrayDeque<Long> decodeSamples = new ArrayDeque<>();
        FrameQueue queue = new FrameQueue();
        Thread reader = new Thread(() -> {
            try {
                while (running) {
                    StreamProtocol.Frame next = StreamProtocol.readFrame(in);
                    if (next == null) {
                        break;
                    }
                    if (next.codec == codecByte) {
                        queue.put(next);
                    }
                }
            } catch (InterruptedException interrupted) {
                Thread.currentThread().interrupt();
            } catch (IOException error) {
                Log.w(TAG, "network reader ended", error);
            } finally {
                queue.close();
            }
        }, "remotif-screen-net");
        reader.start();

        try {
            while (running) {
                StreamProtocol.Frame frame;
                try {
                    frame = queue.take();
                } catch (InterruptedException interrupted) {
                    Thread.currentThread().interrupt();
                    break;
                }
                if (frame == null) {
                    if (localBenchmark) {
                        long deadline = SystemClock.elapsedRealtime() + 3000;
                        while (running && !arrivals.isEmpty() && SystemClock.elapsedRealtime() < deadline) {
                            sleep(10);
                        }
                        break;
                    }
                    throw new IOException("the PC disconnected the stream");
                }
                if (!configured) {
                    if (!frame.keyframe()) {
                        lastIdrAt = requestIdrIfDue(out, lastIdrAt);
                        continue;
                    }
                    byte[][] sets = HEVC.equals(mime)
                            ? StreamProtocol.hevcParameterSets(frame.payload)
                            : StreamProtocol.parameterSets(frame.payload);
                    if (sets == null) {
                        lastIdrAt = requestIdrIfDue(out, lastIdrAt);
                        continue;
                    }
                    long configureStartedAtNs = System.nanoTime();
                    videoBasePtsUs = frame.ptsUs;
                    sizeVideoSurface();
                    MediaFormat format = MediaFormat.createVideoFormat(
                            mime, sourceWidth, sourceHeight);
                    format.setInteger(MediaFormat.KEY_FRAME_RATE, sourceFps);
                    // Screen capture is SDR. Do not let UHD resolution imply BT.2020.
                    format.setInteger(MediaFormat.KEY_COLOR_STANDARD, MediaFormat.COLOR_STANDARD_BT709);
                    format.setInteger(MediaFormat.KEY_COLOR_TRANSFER, MediaFormat.COLOR_TRANSFER_SDR_VIDEO);
                    format.setInteger(MediaFormat.KEY_COLOR_RANGE, MediaFormat.COLOR_RANGE_LIMITED);
                    format.setByteBuffer("csd-0", ByteBuffer.wrap(sets[0]));
                    if (sets.length > 1) {
                        format.setByteBuffer("csd-1", ByteBuffer.wrap(sets[1]));
                    }
                    if (Build.VERSION.SDK_INT >= 30) {
                        format.setInteger(MediaFormat.KEY_LOW_LATENCY, 1);
                    }
                    // MediaTek exposes a low-latency decode path on newer
                    // decoders; HEVC is the codec that path is tuned for.
                    format.setInteger(MediaFormat.KEY_OPERATING_RATE, 60);
                    format.setInteger(MediaFormat.KEY_PRIORITY, 0);
                    // A 1080p keyframe is a few hundred kilobytes; give the
                    // decoder room without unbounded allocations.
                    format.setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, 4 * 1024 * 1024);
                    DecoderChoice choice = chooseDecoder(mime);
                    boolean useTunnel = choice.tunneled && (!localBenchmark || benchmarkRender);
                    if (useTunnel) {
                        tunnelClock = new TunnelClock();
                        format.setFeatureEnabled(MediaCodecInfo.CodecCapabilities.FEATURE_TunneledPlayback, true);
                        format.setInteger(MediaFormat.KEY_AUDIO_SESSION_ID, tunnelClock.sessionId());
                    }
                    codec = createDecoder(choice);
                    Log.i(TAG, "configure " + sourceWidth + "x" + sourceHeight + "@" + sourceFps
                            + " on " + choice.name);
                    codec.configure(format, surface, null, 0);
                    if (!localBenchmark || benchmarkRender) {
                        codec.setOnFrameRenderedListener((decoder, pts, atNs) -> {
                            if (pts != Long.MAX_VALUE) recordOutput(pts, atNs, arrivals, released, framesSinceStats, decodeSamples);
                        }, main);
                    }
                    codec.start();
                    final MediaCodec decoder = codec;
                    outputWorker = new Thread(() -> {
                        Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_DISPLAY);
                        MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
                        long presentationBaseNs = -1;
                        try {
                            while (draining.get()) {
                                int output = decoder.dequeueOutputBuffer(info, 10000);
                                if (output >= 0) {
                                    long nowNs = System.nanoTime();
                                    if (presentationBaseNs < 0) presentationBaseNs = nowNs - info.presentationTimeUs * 1000;
                                    if (localBenchmark && !benchmarkRender) {
                                        decoder.releaseOutputBuffer(output, false);
                                    } else {
                                        decoder.releaseOutputBuffer(output, localBenchmark
                                                ? presentationBaseNs + info.presentationTimeUs * 1000 : nowNs);
                                    }
                                    if (localBenchmark && !benchmarkRender) {
                                        recordOutput(info.presentationTimeUs, System.nanoTime(), arrivals,
                                                released, framesSinceStats, decodeSamples);
                                    }
                                } else if (output == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                                    Log.i(TAG, "output format " + decoder.getOutputFormat());
                                }
                            }
                        } catch (RuntimeException error) {
                            outputFailure.set(error);
                        }
                    }, "remotif-screen-output");
                    if (!useTunnel) outputWorker.start();
                    else outputWorker = null;
                    configured = true;
                    setHud("receiving");
                    Log.i(TAG, "decoder started tunneled=" + useTunnel + " mime=" + mime);
                    if (!localBenchmark) {
                        freshKeyframeAfterUs = frame.ptsUs + (System.nanoTime() - configureStartedAtNs) / 1000;
                        waitingForFreshKeyframe = true;
                        StreamProtocol.writeIdrRequest(out);
                        continue;
                    }
                }
                if (waitingForFreshKeyframe) {
                    if (!frame.keyframe() || frame.ptsUs < freshKeyframeAfterUs) continue;
                    videoBasePtsUs = frame.ptsUs;
                    waitingForFreshKeyframe = false;
                }

                if (tunnelClock != null) tunnelClock.check();
                int input = -1;
                while (running && input < 0) {
                    if (outputFailure.get() != null) {
                        throw new IOException("decoder output failed", outputFailure.get());
                    }
                    long inputAt = System.nanoTime();
                    input = codec.dequeueInputBuffer(1000);
                    inputWaitNs += System.nanoTime() - inputAt;
                }
                if (!running) {
                    break;
                }
                ByteBuffer buffer = codec.getInputBuffer(input);
                if (buffer == null) {
                    throw new IOException("decoder returned no input buffer");
                } else if (buffer.capacity() < frame.payload.length) {
                    throw new IOException("decoder input buffer is smaller than the keyframe");
                } else {
                    buffer.clear();
                    buffer.put(frame.payload);
                    long presentationUs = frame.ptsUs - videoBasePtsUs;
                    arrivals.put(presentationUs, System.nanoTime());
                    long submitAt = System.nanoTime();
                    codec.queueInputBuffer(input, 0, frame.payload.length, presentationUs,
                            frame.keyframe() ? MediaCodec.BUFFER_FLAG_KEY_FRAME : 0);
                    submitNs += System.nanoTime() - submitAt;
                    queued++;
                    if (tunnelClock != null && !clockStarted) {
                        tunnelClock.start();
                        clockStarted = true;
                    }
                }
                long now = SystemClock.elapsedRealtime();
                if (now - lastStatsAt >= STATS_INTERVAL_MS) {
                    int queueDepth = arrivals.size();
                    int p50;
                    synchronized (decodeSamples) { p50 = median(decodeSamples); }
                    int outputFrames = framesSinceStats.getAndSet(0);
                    StreamProtocol.writeStats(out, outputFrames, p50, queueDepth);
                    Log.i(TAG, "decode stats frames=" + outputFrames + " intervalMs="
                            + (now - lastStatsAt) + " queue=" + queueDepth + " p50ms=" + p50
                            + " callsMs input=" + inputWaitNs / 1000000
                            + " submit=" + submitNs / 1000000);
                    inputWaitNs = submitNs = 0;
                    setHud(String.format(Locale.US, "%d fps  %d ms  q%d",
                            outputFrames, p50, queueDepth));
                    lastStatsAt = now;
                }
            }
            try {
                StreamProtocol.writeBye(out);
            } catch (IOException ignored) {
            }
        } finally {
            Log.i(TAG, "decode total queued=" + queued + " released=" + released.get() + " elapsedMs="
                    + (SystemClock.elapsedRealtime() - decodeStartedAt));
            queue.close();
            reader.interrupt();
            draining.set(false);
            if (outputWorker != null) {
                try {
                    outputWorker.join();
                } catch (InterruptedException interrupted) {
                    Thread.currentThread().interrupt();
                }
            }
            arrivals.clear();
            if (tunnelClock != null) tunnelClock.close();
            if (codec != null) {
                try {
                    codec.stop();
                } catch (RuntimeException ignored) {
                }
                try {
                    codec.release();
                } catch (RuntimeException ignored) {
                }
            }
        }
    }

    private static void recordOutput(long pts, long renderedAtNs, ConcurrentHashMap<Long, Long> arrivals,
                              AtomicInteger released, AtomicInteger framesSinceStats,
                              ArrayDeque<Long> decodeSamples) {
        released.incrementAndGet();
        framesSinceStats.incrementAndGet();
        Long inputAt = arrivals.remove(pts);
        arrivals.keySet().removeIf(candidate -> candidate < pts);
        if (inputAt != null) {
            synchronized (decodeSamples) {
                decodeSamples.addLast(Math.max(0L, renderedAtNs - inputAt) / 1000000L);
                while (decodeSamples.size() > MAX_DECODE_SAMPLES) decodeSamples.removeFirst();
            }
        }
    }

    private static final class DecoderChoice {
        final String name;
        final boolean tunneled;
        DecoderChoice(String name, boolean tunneled) { this.name = name; this.tunneled = tunneled; }
    }

    private DecoderChoice chooseDecoder(String mime) throws IOException {
        DecoderChoice ordinarySurface = null;
        for (MediaCodecInfo info : new MediaCodecList(MediaCodecList.REGULAR_CODECS).getCodecInfos()) {
            if (info.isEncoder()) continue;
            boolean hardware = Build.VERSION.SDK_INT >= 29 ? info.isHardwareAccelerated()
                    : !info.getName().startsWith("OMX.google") && !info.getName().startsWith("c2.android");
            if (!hardware) continue;
            for (String type : info.getSupportedTypes()) {
                if (!mime.equalsIgnoreCase(type)) continue;
                MediaCodecInfo.CodecCapabilities caps = info.getCapabilitiesForType(mime);
                MediaCodecInfo.VideoCapabilities video = caps.getVideoCapabilities();
                boolean supportsRate = video.areSizeAndRateSupported(sourceWidth, sourceHeight, sourceFps);
                Log.i(TAG, "hardware " + info.getName() + " supports source rate=" + supportsRate
                        + " performance points=" + (Build.VERSION.SDK_INT >= 29
                        ? video.getSupportedPerformancePoints() : "unavailable"));
                if (supportsRate) {
                    DecoderChoice choice = new DecoderChoice(info.getName(), caps.isFeatureSupported(
                            MediaCodecInfo.CodecCapabilities.FEATURE_TunneledPlayback));
                    if (choice.tunneled) return choice;
                    if (ordinarySurface == null) ordinarySurface = choice;
                }
            }
        }
        if (ordinarySurface != null) return ordinarySurface;
        throw new IOException("No hardware decoder supports " + mime + " " + sourceWidth + "x" + sourceHeight + "@" + sourceFps);
    }

    private static MediaCodec createDecoder(DecoderChoice choice) throws IOException {
        return MediaCodec.createByCodecName(choice.name);
    }

    private long requestIdrIfDue(DataOutputStream out, long lastIdrAt) throws IOException {
        long now = SystemClock.elapsedRealtime();
        if (now - lastIdrAt >= IDR_RETRY_MS) {
            StreamProtocol.writeIdrRequest(out);
            return now;
        }
        return lastIdrAt;
    }

    private static int median(ArrayDeque<Long> samples) {
        if (samples.isEmpty()) {
            return 0;
        }
        long[] sorted = new long[samples.size()];
        int index = 0;
        for (long sample : samples) {
            sorted[index++] = sample;
        }
        java.util.Arrays.sort(sorted);
        return (int) sorted[sorted.length / 2];
    }

    private static void sleep(long millis) {
        try {
            Thread.sleep(millis);
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
        }
    }

    private static final class FatalStreamException extends IOException {
        FatalStreamException(String message) {
            super(message);
        }
    }
}







