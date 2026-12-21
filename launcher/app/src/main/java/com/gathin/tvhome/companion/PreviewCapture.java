package com.gathin.tvhome.companion;

import android.app.Activity;
import android.graphics.Bitmap;
import android.os.Handler;
import android.os.Looper;
import android.view.PixelCopy;
import android.view.View;
import android.view.Window;

import java.io.ByteArrayOutputStream;
import java.lang.ref.WeakReference;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/**
 * Real pixels of Remotif's own Home window for the TV-direct phone preview.
 *
 * <p>{@link PixelCopy} copies the composited window, so the design background, the shader
 * TextureView, widgets and focus ring are all included. It needs no MediaProjection grant and
 * captures nothing outside this app. While another app (or the companion setup screen) is in
 * front, there is no Home window to copy and the caller gets null instead of a stale picture.
 */
public final class PreviewCapture {

    private static final long MIN_INTERVAL_MS = 700;
    private static WeakReference<Activity> current = new WeakReference<>(null);
    private static byte[] cached;
    private static long cachedAt;
    private static boolean inFlight;

    private PreviewCapture() {
    }

    public static void attach(Activity activity) {
        current = new WeakReference<>(activity);
    }

    public static void detach(Activity activity) {
        if (current.get() == activity) current = new WeakReference<>(null);
    }

    /** JPEG bytes, or null when Home is not the visible Remotif window. */
    static synchronized byte[] jpeg(int width) {
        Activity activity = current.get();
        if (activity == null || activity.isFinishing() || activity.isDestroyed()) return null;
        long now = System.currentTimeMillis();
        if (cached != null && now - cachedAt < MIN_INTERVAL_MS) return cached;
        if (inFlight) return cached;
        inFlight = true;
        try {
            byte[] shot = copy(activity, Math.max(320, Math.min(width, 1280)));
            if (shot != null) {
                cached = shot;
                cachedAt = System.currentTimeMillis();
            }
            return shot;
        } finally {
            inFlight = false;
        }
    }

    private static byte[] copy(Activity activity, int targetWidth) {
        final CountDownLatch latch = new CountDownLatch(1);
        final byte[][] out = new byte[1][];
        activity.runOnUiThread(() -> {
            Window window = activity.getWindow();
            View decor = window.getDecorView();
            int width = decor.getWidth();
            int height = decor.getHeight();
            if (width <= 0 || height <= 0) {
                latch.countDown();
                return;
            }
            int shotWidth = Math.min(targetWidth, width);
            int shotHeight = Math.max(1, Math.round(height * (shotWidth / (float) width)));
            Bitmap bitmap = Bitmap.createBitmap(shotWidth, shotHeight, Bitmap.Config.ARGB_8888);
            try {
                PixelCopy.request(window, bitmap, result -> {
                    try {
                        if (result == PixelCopy.SUCCESS) {
                            ByteArrayOutputStream jpeg = new ByteArrayOutputStream(96 * 1024);
                            bitmap.compress(Bitmap.CompressFormat.JPEG, 82, jpeg);
                            out[0] = jpeg.toByteArray();
                        }
                    } finally {
                        bitmap.recycle();
                        latch.countDown();
                    }
                }, new Handler(Looper.getMainLooper()));
            } catch (Throwable failure) {
                bitmap.recycle();
                latch.countDown();
            }
        });
        try {
            latch.await(1800, TimeUnit.MILLISECONDS);
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
        }
        return out[0];
    }
}
