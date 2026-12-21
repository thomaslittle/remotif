package com.gathin.tvhome.design;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.PixelFormat;
import android.hardware.display.DisplayManager;
import android.hardware.display.VirtualDisplay;
import android.media.Image;
import android.media.ImageReader;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Looper;
import android.os.SystemClock;
import android.util.DisplayMetrics;
import android.util.Log;

import com.gathin.tvhome.core.doc.ThemeDocument;

import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.Locale;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;

/**
 * The bounded offscreen renderer behind {@link DesignRenderReceiver}. One request at a time:
 * a private, own-content VirtualDisplay at the requested size, a Presentation hosting the real
 * {@link DesignHost}, and an ImageReader capturing the composited result as lossless PNG.
 *
 * <p>This is deliberately a proof, not a claim of pixel parity. A shader is a separate
 * SurfaceView/EGL layer; whether the framework composes it into this virtual display is recorded
 * in the sidecar, and a gradient fallback is never called a successful shader render.
 */
final class DesignRenderProbe {
    private static final String TAG = "RemotifRenderProbe";
    private static final AtomicInteger RUNNING = new AtomicInteger();
    private static final int MAX_REQUEST_BYTES = 128 * 1024;
    private static final long SETTLE_MS = 1_500;

    private DesignRenderProbe() {}

    static void render(Context context, Intent intent, BroadcastReceiver.PendingResult pending) {
        if (RUNNING.getAndIncrement() != 0) {
            RUNNING.decrementAndGet();
            finish(pending);
            return;
        }
        String request = safe(intent.getStringExtra("request"), 64, "request");
        String revision = safe(intent.getStringExtra("revision"), 128, "");
        String surfaceName = "screensaver".equals(intent.getStringExtra("surface")) ? "screensaver" : "home";
        int width = clamp(intent.getIntExtra("width", 1920), 320, 3840);
        int height = clamp(intent.getIntExtra("height", 1080), 180, 2160);
        int density = clamp(intent.getIntExtra("density", 0), 0, 640);
        if (request == null) {
            RUNNING.decrementAndGet();
            finish(pending);
            return;
        }
        new Thread(() -> {
            try {
                renderOne(context, request, revision, surfaceName, width, height, density);
            } catch (Throwable error) {
                Log.w(TAG, "render failed", error);
                try {
                    writeFailure(context, request, revision, width, height, error.toString());
                } catch (Throwable ignored) {}
            } finally {
                RUNNING.decrementAndGet();
                finish(pending);
            }
        }, "remotif-render-probe").start();
    }

    private static void renderOne(Context context, String request, String revision, String surfaceName,
                                  int width, int height, int density) throws Exception {
        long started = SystemClock.elapsedRealtime();
        File dir = outputDir(context);
        if (!dir.isDirectory() && !dir.mkdirs()) throw new IllegalStateException("No output directory");
        File requestFile = new File(dir, "request-" + request + ".json");
        String json = readText(requestFile, MAX_REQUEST_BYTES);
        ThemeDocument document = DesignStore.parse(json);
        if (document == null) throw new IllegalArgumentException("Invalid design document");

        if (density <= 0) {
            DisplayMetrics metrics = context.getResources().getDisplayMetrics();
            density = metrics.densityDpi;
        }
        ImageReader reader = ImageReader.newInstance(width, height, PixelFormat.RGBA_8888, 3);
        HandlerThread imageThread = new HandlerThread("remotif-render-image");
        imageThread.start();
        Handler imageHandler = new Handler(imageThread.getLooper());
        CountDownLatch frames = new CountDownLatch(1);
        AtomicInteger frameCount = new AtomicInteger();
        reader.setOnImageAvailableListener(source -> {
            if (frameCount.incrementAndGet() == 1) frames.countDown();
        }, imageHandler);

        DisplayManager manager = (DisplayManager) context.getSystemService(Context.DISPLAY_SERVICE);
        VirtualDisplay display = manager.createVirtualDisplay(
                "remotif-render", width, height, density, reader.getSurface(),
                DisplayManager.VIRTUAL_DISPLAY_FLAG_PRESENTATION
                        | DisplayManager.VIRTUAL_DISPLAY_FLAG_OWN_CONTENT_ONLY);
        if (display == null) throw new IllegalStateException("VirtualDisplay unavailable");

        AtomicReference<Object[]> views = new AtomicReference<>();
        CountDownLatch shown = new CountDownLatch(1);
        AtomicReference<Throwable> setupError = new AtomicReference<>();
        runOnMain(() -> {
            try {
                android.app.Presentation presentation = new android.app.Presentation(
                        context, display.getDisplay(), android.R.style.Theme_DeviceDefault_NoActionBar_Fullscreen);
                DesignSurface surface = new DesignSurface(presentation.getContext());
                presentation.setContentView(surface);
                DesignHost host = new DesignHost(presentation.getContext(), surface);
                host.show(document, surfaceName, surfaceName.equals("screensaver"));
                presentation.show();
                host.start();
                views.set(new Object[]{presentation, host, surface});
            } catch (Throwable error) {
                setupError.set(error);
            } finally {
                shown.countDown();
            }
        });
        if (!shown.await(5, TimeUnit.SECONDS)) throw new IllegalStateException("Presentation setup timed out");
        if (setupError.get() != null) throw new IllegalStateException("Presentation failed: " + setupError.get());

        Thread.sleep(SETTLE_MS);
        boolean gotFrame = frames.await(4, TimeUnit.SECONDS);
        Bitmap bitmap = null;
        Image image = null;
        if (gotFrame) {
            image = reader.acquireLatestImage();
            if (image != null) bitmap = toBitmap(image, width, height);
        }
        if (bitmap == null) {
            writeFailure(context, request, revision, width, height, "No composited frame arrived");
            cleanup(views.get(), display, reader, imageThread);
            return;
        }
        File png = new File(dir, "frame-" + request + ".png");
        try (FileOutputStream out = new FileOutputStream(png)) {
            if (!bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)) {
                throw new IllegalStateException("PNG encode failed");
            }
        } finally {
            bitmap.recycle();
            image.close();
        }
        long capturedAt = System.currentTimeMillis();
        writeSidecar(context, request, revision, surfaceName, width, height, density, png,
                capturedAt, SystemClock.elapsedRealtime() - started, null);
        cleanup(views.get(), display, reader, imageThread);
    }

    private static Bitmap toBitmap(Image image, int width, int height) {
        Image.Plane plane = image.getPlanes()[0];
        ByteBuffer buffer = plane.getBuffer();
        int rowStride = plane.getRowStride();
        int pixelStride = plane.getPixelStride();
        if (rowStride == width * pixelStride) {
            Bitmap bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
            buffer.rewind();
            bitmap.copyPixelsFromBuffer(buffer);
            return bitmap;
        }
        byte[] row = new byte[rowStride];
        ByteBuffer packed = ByteBuffer.allocateDirect(width * height * 4);
        for (int y = 0; y < height; y++) {
            buffer.position(y * rowStride);
            int count = Math.min(rowStride, width * 4);
            buffer.get(row, 0, count);
            packed.put(row, 0, width * 4);
        }
        packed.rewind();
        Bitmap bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
        bitmap.copyPixelsFromBuffer(packed);
        return bitmap;
    }

    private static void cleanup(Object[] views, VirtualDisplay display, ImageReader reader, HandlerThread thread) {
        runOnMain(() -> {
            if (views != null) {
                try { ((DesignHost) views[1]).release(); } catch (Throwable ignored) {}
                try { ((android.app.Presentation) views[0]).dismiss(); } catch (Throwable ignored) {}
            }
        });
        try { display.release(); } catch (Throwable ignored) {}
        try { reader.close(); } catch (Throwable ignored) {}
        try { thread.quitSafely(); } catch (Throwable ignored) {}
    }

    private static void writeFailure(Context context, String request, String revision, int width, int height, String error)
            throws Exception {
        noFile(context, request, "frame-" + request + ".png");
        writeSidecar(context, request, revision, "home", width, height, 0, null,
                System.currentTimeMillis(), 0, error);
    }

    private static void writeSidecar(Context context, String request, String revision, String surface,
                                     int width, int height, int density, File png, long capturedAt,
                                     long renderMs, String error) throws Exception {
        File dir = outputDir(context);
        JSONObject sidecar = new JSONObject();
        sidecar.put("schemaVersion", 1);
        sidecar.put("request", request);
        sidecar.put("desktopRevision", revision);
        sidecar.put("surface", surface);
        sidecar.put("width", width);
        sidecar.put("height", height);
        sidecar.put("densityDpi", density);
        sidecar.put("capturedAt", capturedAt);
        sidecar.put("renderMs", renderMs);
        sidecar.put("revisionTagged", !revision.isEmpty());
        sidecar.put("losslessPng", png != null && png.isFile());
        sidecar.put("limitations", "Private VirtualDisplay + Presentation + ImageReader. The shader is a separate SurfaceView/EGL layer; its presence is not guaranteed to compose into this capture. Live sources may still be pending or stale. This is an isolated render, not a claim of pixel parity with the physical TV.");
        sidecar.put("shader", shaderStatus(context));
        if (png != null && png.isFile()) {
            sidecar.put("pngSha256", sha256(readBytes(png, 32 * 1024 * 1024)));
            sidecar.put("pngBytes", png.length());
        }
        if (error != null) sidecar.put("error", error);
        File file = new File(dir, "frame-" + request + ".json");
        writeText(file, sidecar.toString());
    }

    private static JSONObject shaderStatus(Context context) {
        try {
            File file = new File(new File(context.getFilesDir(), "diagnostics"), "shader.json");
            String text = readText(file, 16 * 1024);
            return text.isEmpty() ? new JSONObject() : new JSONObject(text);
        } catch (Throwable error) {
            return new JSONObject();
        }
    }

    private static File outputDir(Context context) {
        File base = context.getExternalFilesDir(null);
        if (base == null) base = context.getFilesDir();
        return new File(base, "render-proof");
    }

    private static void runOnMain(Runnable runnable) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            runnable.run();
            return;
        }
        CountDownLatch done = new CountDownLatch(1);
        new Handler(Looper.getMainLooper()).post(() -> {
            try { runnable.run(); } finally { done.countDown(); }
        });
        try { done.await(5, TimeUnit.SECONDS); } catch (InterruptedException ignored) { Thread.currentThread().interrupt(); }
    }

    private static void finish(BroadcastReceiver.PendingResult pending) {
        try { pending.finish(); } catch (Throwable ignored) {}
    }

    private static String safe(String value, int max, String fallback) {
        if (value == null || value.isEmpty() || value.length() > max) return fallback;
        for (int i = 0; i < value.length(); i++) {
            char c = value.charAt(i);
            if (!(Character.isLetterOrDigit(c) || c == '-' || c == '_' || c == ':')) return fallback;
        }
        return value;
    }

    private static int clamp(int value, int min, int max) {
        return Math.max(min, Math.min(max, value));
    }

    private static String readText(File file, int max) throws Exception {
        return new String(readBytes(file, max), StandardCharsets.UTF_8);
    }

    private static byte[] readBytes(File file, int max) throws Exception {
        if (!file.isFile() || file.length() > max) throw new IllegalArgumentException("Unsupported file");
        try (InputStream in = new FileInputStream(file); ByteArrayOutputStream out = new ByteArrayOutputStream()) {
            byte[] buffer = new byte[16 * 1024];
            int read;
            while ((read = in.read(buffer)) != -1) out.write(buffer, 0, read);
            return out.toByteArray();
        }
    }

    private static void writeText(File file, String text) throws Exception {
        try (FileOutputStream out = new FileOutputStream(file)) {
            out.write(text.getBytes(StandardCharsets.UTF_8));
        }
    }

    private static void noFile(Context context, String request, String name) {
        File file = new File(outputDir(context), name);
        if (file.exists()) file.delete();
    }

    private static String sha256(byte[] bytes) throws Exception {
        MessageDigest digest = MessageDigest.getInstance("SHA-256");
        byte[] hash = digest.digest(bytes);
        StringBuilder out = new StringBuilder(hash.length * 2);
        for (byte value : hash) out.append(String.format(Locale.US, "%02x", value));
        return out.toString();
    }
}
