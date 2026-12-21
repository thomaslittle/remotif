package com.gathin.tvhome.design.shader;

import android.app.ActivityManager;
import android.content.Context;
import android.content.pm.ConfigurationInfo;
import android.opengl.EGL14;
import android.opengl.EGLConfig;
import android.opengl.EGLContext;
import android.opengl.EGLDisplay;
import android.opengl.EGLSurface;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Looper;
import android.os.SystemClock;
import android.util.Log;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.ViewGroup;

import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;

/**
 * The shader background layer: a {@link SurfaceView} fed by a dedicated EGL thread. Its buffer is
 * its own hardware layer, composited by the system behind the window (which is transparent over
 * it while the shader runs; the design background view is hidden underneath), so a new shader
 * frame never makes the app recomposite its widgets: the dashboard redraws only when it changes.
 * A TextureView did the opposite: every shader frame redrew the whole window through the app's
 * renderer, which cost 10-20% of the frame on a Mali-G52 with a widget-heavy design.
 * Rendering pauses with the host; the EGL context and program are released on detach.
 *
 * <p>The layer owns the buffer size with {@link SurfaceHolder#setFixedSize}, and the system
 * scales it to the view. The EGL thread still passes the real destination size to the renderer
 * every frame, so a destination resized behind our back is drawn full-bleed.
 *
 * <p>If GL cannot start, the view reports failure and removes itself, leaving the design's
 * gradient visible.
 */
public final class ShaderBackdrop extends SurfaceView implements SurfaceHolder.Callback {
    private static final String TAG = "ShaderBackdrop";
    /** {@link ShaderConfig#sceneSize} for the base scenes; atmos composites its final pass (droplets, moon, stars) at the full 1080p UI size. */
    private volatile int BUFFER_WIDTH;
    private volatile int BUFFER_HEIGHT;
    private static final long FRAME_MS = 16_666_667L;
    /** Time after start before the adaptive governor may lower the render size. */
    private static final long WARMUP_MS = 8_000L;
    private static final java.util.concurrent.atomic.AtomicInteger LAYERS =
            new java.util.concurrent.atomic.AtomicInteger();

    private final ShaderRenderer renderer;
    private final int layerId;
    private final Runnable onUnavailable;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Object lock = new Object();

    private HandlerThread thread;
    private Handler threadHandler;
    private Surface texture;
    private EGLDisplay display = EGL14.EGL_NO_DISPLAY;
    private EGLSurface eglSurface = EGL14.EGL_NO_SURFACE;
    private EGLContext eglContext = EGL14.EGL_NO_CONTEXT;

    private volatile boolean running;
    private volatile boolean paused = true;
    private volatile boolean released;
    private volatile float focusX = 0.5f;
    private volatile float focusY = 0.5f;
    private volatile boolean focusPending;
    /** Throttle for re-asserting the design buffer size after a framework resize. */
    private volatile long lastBufferRestore;

    private final ShaderConfig config;
    private final File mediaDir;
    private final File statusFile;
    private final long startedAt;
    private volatile String lastError;
    private int slowWindows;
    private int windows;
    private int tier;

    /**
     * Records the layer's health where the desktop can read it ({@code files/diagnostics/shader.json},
     * served to agents by {@code read_shader_diagnostics}) and, for base scenes, lowers the render
     * size by a fifth when three consecutive two-second windows after an eight second warm-up run slower than ~48 fps, so an author's
     * heavy shader degrades to a softer picture instead of stuttering.
     */
    private void onStats(float avgMs, float p95Ms, int frames, boolean video) {
        windows++;
        if (avgMs > 20.5f) slowWindows++;
        else slowWindows = 0;
        // Judge only a settled layer: the first seconds carry the video decoder start, shader compile
        // and every widget's entrance animation, which say nothing about steady cost.
        boolean settled = SystemClock.elapsedRealtime() - startedAt > WARMUP_MS;
        if (config.adaptive && !ShaderConfig.ATMOS.equals(config.scene) && settled && slowWindows >= 3
                && tier < 4) {
            int w = Math.round(BUFFER_WIDTH * 0.8f / 2f) * 2;
            int h = Math.round(BUFFER_HEIGHT * 0.8f / 2f) * 2;
            if (w >= 320 && h >= 180) {
                BUFFER_WIDTH = w;
                BUFFER_HEIGHT = h;
                tier++;
                slowWindows = 0;
                Log.i(TAG, "shader layer #" + layerId + " slow (" + avgMs + " ms): render size " + w + "x" + h
                        + " (tier " + tier + ")");
                main.post(this::applyBufferSize);
            }
        }
        writeStatus(avgMs, p95Ms, video);
    }

    private void writeStatus(float avgMs, float p95Ms, boolean video) {
        if (statusFile == null) return;
        try {
            org.json.JSONObject o = new org.json.JSONObject();
            o.put("layer", layerId);
            o.put("scene", config.scene);
            o.put("ok", lastError == null);
            o.put("error", lastError == null ? org.json.JSONObject.NULL : lastError);
            o.put("avgMs", Math.round(avgMs * 10f) / 10f);
            o.put("p95Ms", Math.round(p95Ms * 10f) / 10f);
            o.put("fps", avgMs > 0f ? Math.round(10000f / avgMs) / 10f : 0f);
            o.put("renderSize", new org.json.JSONArray().put(BUFFER_WIDTH).put(BUFFER_HEIGHT));
            o.put("tier", tier);
            o.put("video", config.video == null ? org.json.JSONObject.NULL : config.video);
            o.put("videoPlaying", video);
            o.put("uptimeMs", SystemClock.elapsedRealtime() - startedAt);
            o.put("updatedAt", System.currentTimeMillis());
            File dir = statusFile.getParentFile();
            if (dir != null && !dir.isDirectory() && !dir.mkdirs()) return;
            File tmp = new File(dir, "shader.json.tmp");
            try (FileOutputStream out = new FileOutputStream(tmp)) {
                out.write(o.toString().getBytes(StandardCharsets.UTF_8));
            }
            if (!tmp.renameTo(statusFile)) Log.w(TAG, "could not publish shader status");
        } catch (Exception err) {
            Log.w(TAG, "shader status not written", err);
        }
    }

    public ShaderBackdrop(Context context, ShaderConfig config, Runnable onUnavailable) {
        super(context);
        boolean detail = ShaderConfig.ATMOS.equals(config.scene);
        int[] size = ShaderConfig.sceneSize(config);
        BUFFER_WIDTH = detail ? 1920 : size[0];
        BUFFER_HEIGHT = detail ? 1080 : size[1];
        this.config = config;
        this.startedAt = SystemClock.elapsedRealtime();
        File files = context.getExternalFilesDir(null);
        this.mediaDir = files == null ? new File(context.getFilesDir(), "media") : new File(files, "media");
        this.statusFile = files == null ? null : new File(new File(files, "diagnostics"), "shader.json");
        this.layerId = LAYERS.incrementAndGet();
        this.onUnavailable = onUnavailable;
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        setFocusable(false);
        setFocusableInTouchMode(false);
        getHolder().setFormat(android.graphics.PixelFormat.RGBX_8888);
        getHolder().setFixedSize(BUFFER_WIDTH, BUFFER_HEIGHT);
        renderer = new ShaderRenderer(context.getAssets(), mediaDir, new ShaderRenderer.Host() {
            @Override
            public void stats(float avgMs, float p95Ms, int frames, boolean video) {
                onStats(avgMs, p95Ms, frames, video);
            }

            @Override
            public void error(String message) {
                lastError = message;
                writeStatus(0f, 0f, false);
            }
        }, config, layerId, () -> {
        }, this::fail);
        getHolder().addCallback(this);
        Log.i(TAG, "shader layer #" + layerId + " created");
    }

    public static boolean supported(Context context) {
        ActivityManager am = (ActivityManager) context.getSystemService(Context.ACTIVITY_SERVICE);
        if (am == null) return false;
        ConfigurationInfo info = am.getDeviceConfigurationInfo();
        return info != null && info.reqGlEsVersion >= 0x20000;
    }

    /** Nudges the shader's two blobs in opposite directions on a focus change. */
    /** Live sky conditions for the {@code atmos} shader; safe from any thread. */
    public void atmosphere(Atmosphere next) {
        renderer.atmosphere(next);
    }

    public void focus(float nx, float ny) {
        focusX = nx;
        focusY = ny;
        focusPending = true;
    }

    public void resumeShader() {
        if (released) return;
        applyBufferSize();
        renderer.pauseVideo(false);
        synchronized (lock) {
            paused = false;
            lock.notifyAll();
        }
    }

    public void pauseShader() {
        renderer.pauseVideo(true);
        synchronized (lock) {
            paused = true;
            lock.notifyAll();
        }
    }

    public void release() {
        if (released) return;
        released = true;
        stopThread();
        if (getParent() instanceof ViewGroup) ((ViewGroup) getParent()).removeView(this);
        Log.i(TAG, "shader layer #" + layerId + " released");
    }

    // ---- surface ------------------------------------------------------------------------------

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        if (released) return;
        synchronized (lock) {
            texture = holder.getSurface();
        }
        startThread();
        resumeShader();
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        // The renderer reads the real EGL surface size every frame.
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        // The GL thread must let go of the surface before this returns.
        synchronized (lock) {
            texture = null;
        }
        stopThread();
    }

    // ---- render thread -----------------------------------------------------------------------

    /** Keeps the surface at the shader's design resolution; the system scales it to the view. */
    private void applyBufferSize() {
        if (released) return;
        if (Looper.myLooper() != Looper.getMainLooper()) {
            main.post(this::applyBufferSize);
            return;
        }
        try {
            getHolder().setFixedSize(BUFFER_WIDTH, BUFFER_HEIGHT);
            Log.d(TAG, "shader layer #" + layerId + " buffer " + BUFFER_WIDTH + "x"
                    + BUFFER_HEIGHT);
        } catch (RuntimeException err) {
            Log.w(TAG, "shader layer #" + layerId + " could not restore the buffer size", err);
        }
    }

    private void startThread() {
        if (thread != null) return;
        running = true;
        thread = new HandlerThread("remotif-shader-gl");
        thread.start();
        threadHandler = new Handler(thread.getLooper());
        threadHandler.post(this::renderLoop);
    }

    /**
     * Stops the GL thread. EGL is owned by that thread only: it destroys the display and its
     * context when the loop ends, so this never calls into EGL from the UI thread (doing so
     * while a frame is in flight terminates a display another thread is still using).
     */
    private void stopThread() {
        running = false;
        paused = false;
        synchronized (lock) {
            lock.notifyAll();
        }
        HandlerThread t = thread;
        thread = null;
        threadHandler = null;
        if (t != null) {
            t.quitSafely();
            try {
                t.join(700);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
            if (t.isAlive()) {
                // The frame in flight finishes and the GL thread releases EGL itself.
                Log.w(TAG, "shader layer #" + layerId + " GL thread still finishing a frame");
            }
        }
    }

    private void renderLoop() {
        boolean es3 = initEgl();
        if (display == EGL14.EGL_NO_DISPLAY) {
            fail();
            return;
        }
        try {
            renderer.onSurfaceCreated(es3);
            renderer.onDestinationSize(surfaceWidth(), surfaceHeight());
        } catch (RuntimeException | OutOfMemoryError err) {
            Log.e(TAG, "shader renderer failed to start", err);
            fail();
            renderer.release();
            destroyEgl();
            return;
        }

        long nextFrame = System.nanoTime() + FRAME_MS;
        while (running) {
            Surface st;
            synchronized (lock) {
                while (paused && running) {
                    try {
                        lock.wait(250);
                    } catch (InterruptedException e) {
                        Thread.currentThread().interrupt();
                        break;
                    }
                }
                st = texture;
            }
            if (!running) break;
            if (st == null) {
                SystemClock.sleep(20);
                continue;
            }
            if (focusPending) {
                focusPending = false;
                renderer.focus(focusX, focusY);
            }
            // The EGL surface is the authority for what a pass must cover, so read it every frame.
            // If it is not the design resolution, ask for it back (throttled).
            int destWidth = surfaceWidth();
            int destHeight = surfaceHeight();
            renderer.onDestinationSize(destWidth, destHeight);
            if ((destWidth != BUFFER_WIDTH || destHeight != BUFFER_HEIGHT)
                    && destWidth > 0 && destHeight > 0) {
                long now = SystemClock.elapsedRealtime();
                if (now - lastBufferRestore > 1000L) {
                    lastBufferRestore = now;
                    main.post(this::applyBufferSize);
                }
            }
            try {
                renderer.onDrawFrame();
            } catch (RuntimeException | OutOfMemoryError err) {
                Log.e(TAG, "shader frame failed", err);
                fail();
                break;
            }
            if (!EGL14.eglSwapBuffers(display, eglSurface)) {
                Log.w(TAG, "eglSwapBuffers failed: 0x" + Integer.toHexString(EGL14.eglGetError()));
            }
            // A steady 60 fps deadline: producing frames faster than the panel only wastes power.
            nextFrame += FRAME_MS;
            long wait = nextFrame - System.nanoTime();
            if (wait > 1_000_000L) {
                SystemClock.sleep(wait / 1_000_000L);
            } else if (wait < -FRAME_MS) {
                nextFrame = System.nanoTime();
            }
        }
        // Still the GL thread with the context current: free the programs, buffers and the
        // glitch framebuffer before the context goes away.
        renderer.release();
        destroyEgl();
    }

    /** Returns true when the context is OpenGL ES 3, false for the ES 2 fallback. */
    private boolean initEgl() {
        display = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY);
        if (display == EGL14.EGL_NO_DISPLAY) {
            Log.e(TAG, "no EGL display");
            return false;
        }
        int[] major = new int[1], minor = new int[1];
        if (!EGL14.eglInitialize(display, major, 0, minor, 0)) {
            Log.e(TAG, "eglInitialize failed: 0x" + Integer.toHexString(EGL14.eglGetError()));
            display = EGL14.EGL_NO_DISPLAY;
            return false;
        }
        EGLConfig config = chooseConfig(true);
        boolean es3 = true;
        if (config == null) {
            config = chooseConfig(false);
            es3 = false;
        }
        if (config == null) {
            Log.e(TAG, "no EGL config: 0x" + Integer.toHexString(EGL14.eglGetError()));
            destroyEgl();
            return false;
        }
        int[] contextAttribs = {EGL14.EGL_CONTEXT_CLIENT_VERSION, es3 ? 3 : 2, EGL14.EGL_NONE};
        eglContext = EGL14.eglCreateContext(display, config, EGL14.EGL_NO_CONTEXT, contextAttribs, 0);
        if (eglContext == EGL14.EGL_NO_CONTEXT) {
            Log.e(TAG, "eglCreateContext failed: 0x" + Integer.toHexString(EGL14.eglGetError()));
            destroyEgl();
            return false;
        }
        Surface surface;
        synchronized (lock) {
            surface = texture;
        }
        if (surface == null || !surface.isValid()) {
            destroyEgl();
            return false;
        }
        eglSurface = EGL14.eglCreateWindowSurface(display, config, surface,
                new int[]{EGL14.EGL_NONE}, 0);
        if (eglSurface == EGL14.EGL_NO_SURFACE) {
            Log.e(TAG, "eglCreateWindowSurface failed: 0x"
                    + Integer.toHexString(EGL14.eglGetError()));
            destroyEgl();
            return false;
        }
        if (!EGL14.eglMakeCurrent(display, eglSurface, eglSurface, eglContext)) {
            Log.e(TAG, "eglMakeCurrent failed: 0x" + Integer.toHexString(EGL14.eglGetError()));
            destroyEgl();
            return false;
        }
        EGL14.eglSwapInterval(display, 1);
        return es3;
    }

    private EGLConfig chooseConfig(boolean es3) {
        int renderable = es3 ? 0x40 : EGL14.EGL_OPENGL_ES2_BIT;
        int[] attribs = {
                EGL14.EGL_RENDERABLE_TYPE, renderable,
                EGL14.EGL_RED_SIZE, 8,
                EGL14.EGL_GREEN_SIZE, 8,
                EGL14.EGL_BLUE_SIZE, 8,
                EGL14.EGL_ALPHA_SIZE, 8,
                EGL14.EGL_DEPTH_SIZE, 0,
                EGL14.EGL_NONE
        };
        EGLConfig[] configs = new EGLConfig[1];
        int[] count = new int[1];
        if (!EGL14.eglChooseConfig(display, attribs, 0, configs, 0, 1, count, 0) || count[0] < 1) {
            return null;
        }
        return configs[0];
    }

    private void destroyEgl() {
        if (display != null && display != EGL14.EGL_NO_DISPLAY) {
            EGL14.eglMakeCurrent(display, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE,
                    EGL14.EGL_NO_CONTEXT);
            if (eglSurface != EGL14.EGL_NO_SURFACE) EGL14.eglDestroySurface(display, eglSurface);
            if (eglContext != EGL14.EGL_NO_CONTEXT) EGL14.eglDestroyContext(display, eglContext);
            EGL14.eglTerminate(display);
        }
        display = EGL14.EGL_NO_DISPLAY;
        eglSurface = EGL14.EGL_NO_SURFACE;
        eglContext = EGL14.EGL_NO_CONTEXT;
    }

    /** The window-surface size every pass must cover, 0 when it cannot be read. */
    private int surfaceWidth() {
        return querySurface(EGL14.EGL_WIDTH);
    }

    private int surfaceHeight() {
        return querySurface(EGL14.EGL_HEIGHT);
    }

    private int querySurface(int what) {
        if (display == EGL14.EGL_NO_DISPLAY || eglSurface == EGL14.EGL_NO_SURFACE) return 0;
        int[] value = new int[1];
        return EGL14.eglQuerySurface(display, eglSurface, what, value, 0) ? value[0] : 0;
    }

    private void fail() {
        main.post(() -> {
            if (released) return;
            released = true;
            stopThread();
            if (getParent() instanceof ViewGroup) ((ViewGroup) getParent()).removeView(this);
            if (onUnavailable != null) onUnavailable.run();
        });
    }

    @Override
    protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        applyBufferSize();
    }

    @Override
    protected void onVisibilityChanged(View changedView, int visibility) {
        super.onVisibilityChanged(changedView, visibility);
        if (visibility == VISIBLE) applyBufferSize();
    }

    @Override
    protected void onDetachedFromWindow() {
        if (!released) Log.i(TAG, "shader layer #" + layerId + " detached");
        released = true;
        stopThread();
        super.onDetachedFromWindow();
    }
}
