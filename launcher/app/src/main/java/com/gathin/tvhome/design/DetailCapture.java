package com.gathin.tvhome.design;

import android.app.Activity;
import android.graphics.Bitmap;
import android.graphics.Rect;
import android.graphics.RectF;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.util.Log;
import android.view.PixelCopy;
import android.view.View;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * The screen copies a detail transition needs: the Home at quarter size, blurred once (the
 * backdrop), and the card's texture (the shards). Home takes them ahead of time while a card is
 * focused, so OK starts the transition on the next frame; at OK without a fresh copy they are taken
 * then, and the transition starts anyway and picks each one up as it arrives.
 */
final class DetailCapture {
    private static final String TAG = "RemotifDetail";
    /** Older copies are retaken at OK (a clock or data on the card may have changed). */
    static final long FRESH_MS = 60_000;
    private static final ExecutorService BLUR = Executors.newSingleThreadExecutor(r -> new Thread(r, "remotif-detail-blur"));

    final String cardId;
    final long takenAt = SystemClock.uptimeMillis();
    /** The card's copy rectangle in surface coordinates (a little beyond its outline). */
    final Rect cardRect = new Rect();
    Bitmap home;
    Bitmap card;
    private boolean released;
    private Runnable listener;
    private final Handler main = new Handler(Looper.getMainLooper());

    private DetailCapture(String cardId) {
        this.cardId = cardId;
    }

    boolean fresh() {
        return !released && SystemClock.uptimeMillis() - takenAt < FRESH_MS;
    }

    /** Called on the main thread whenever a copy arrives (and right away if any already has). */
    void listen(Runnable r) {
        listener = r;
        if (r != null && (home != null || card != null)) r.run();
    }

    /** Recycles both copies, now or when they arrive. Main thread. */
    void release() {
        released = true;
        listener = null;
        if (home != null) home.recycle();
        if (card != null) card.recycle();
        home = null;
        card = null;
    }

    /**
     * Copies the Home and the card now, before the caller draws anything new. PixelCopy blocks the
     * main thread for the copy itself (about 20 ms each on the BRAVIA), which is why Home takes
     * these ahead while a card is focused; the blur runs on a worker.
     */
    static DetailCapture take(Activity activity, View surface, String cardId, RectF cardBounds, float unit,
                              float blur, boolean needsCard) {
        DetailCapture c = new DetailCapture(cardId);
        View decor = activity.getWindow().getDecorView();
        int[] origin = new int[2];
        surface.getLocationInWindow(origin);
        long at = SystemClock.uptimeMillis();
        if (blur > 0f) {
            Rect src = new Rect(origin[0], origin[1], origin[0] + surface.getWidth(), origin[1] + surface.getHeight());
            if (src.intersect(0, 0, decor.getWidth(), decor.getHeight())) {
                try {
                    Bitmap home = Bitmap.createBitmap(Math.max(1, src.width() / 4), Math.max(1, src.height() / 4), Bitmap.Config.ARGB_8888);
                    int radius = Math.max(1, Math.round(blur * unit / 4f));
                    PixelCopy.request(activity.getWindow(), src, home, result -> {
                        if (result != PixelCopy.SUCCESS || c.released) {
                            home.recycle();
                            return;
                        }
                        long copied = SystemClock.uptimeMillis();
                        BLUR.execute(() -> {
                            boxBlur(home, radius);
                            c.main.post(() -> {
                                Log.i(TAG, "home copy " + (copied - at) + "ms, blur " + (SystemClock.uptimeMillis() - copied) + "ms");
                                if (c.released) {
                                    home.recycle();
                                    return;
                                }
                                c.home = home;
                                if (c.listener != null) c.listener.run();
                            });
                        });
                    }, c.main);
                } catch (OutOfMemoryError | IllegalArgumentException e) {
                    Log.w(TAG, "no home copy: " + e);
                }
            }
        }
        if (needsCard && !cardBounds.isEmpty()) {
            // A little beyond the outline so the focus border breaks with the card.
            float out = 10 * unit;
            Rect src = new Rect(Math.round(cardBounds.left - out), Math.round(cardBounds.top - out),
                    Math.round(cardBounds.right + out), Math.round(cardBounds.bottom + out));
            src.offset(origin[0], origin[1]);
            if (src.intersect(0, 0, decor.getWidth(), decor.getHeight()) && src.width() > 1 && src.height() > 1) {
                c.cardRect.set(src);
                c.cardRect.offset(-origin[0], -origin[1]);
                try {
                    Bitmap card = Bitmap.createBitmap(src.width(), src.height(), Bitmap.Config.ARGB_8888);
                    PixelCopy.request(activity.getWindow(), src, card, result -> {
                        Log.i(TAG, "card copy " + (SystemClock.uptimeMillis() - at) + "ms");
                        if (result != PixelCopy.SUCCESS || c.released) {
                            card.recycle();
                            return;
                        }
                        c.card = card;
                        if (c.listener != null) c.listener.run();
                    }, c.main);
                } catch (OutOfMemoryError | IllegalArgumentException e) {
                    Log.w(TAG, "no card copy: " + e);
                }
            }
        }
        return c;
    }

    /** Three box passes each way approximate a Gaussian of about {@code r} pixels. */
    private static void boxBlur(Bitmap b, int r) {
        int w = b.getWidth(), h = b.getHeight();
        int[] a = new int[w * h], tmp = new int[w * h];
        b.getPixels(a, 0, w, 0, 0, w, h);
        for (int pass = 0; pass < 3; pass++) {
            box(a, tmp, w, h, r, true);
            box(tmp, a, w, h, r, false);
        }
        b.setPixels(a, 0, w, 0, 0, w, h);
    }

    private static void box(int[] in, int[] out, int w, int h, int r, boolean horizontal) {
        int lines = horizontal ? h : w, len = horizontal ? w : h;
        int step = horizontal ? 1 : w, lineStep = horizontal ? w : 1;
        float inv = 1f / (2 * r + 1);
        for (int line = 0; line < lines; line++) {
            int base = line * lineStep;
            int sa = 0, sr = 0, sg = 0, sb = 0;
            for (int i = -r; i <= r; i++) {
                int px = in[base + Math.max(0, Math.min(len - 1, i)) * step];
                sa += px >>> 24; sr += (px >> 16) & 0xFF; sg += (px >> 8) & 0xFF; sb += px & 0xFF;
            }
            for (int i = 0; i < len; i++) {
                out[base + i * step] = (Math.round(sa * inv) << 24) | (Math.round(sr * inv) << 16)
                        | (Math.round(sg * inv) << 8) | Math.round(sb * inv);
                int add = in[base + Math.min(len - 1, i + r + 1) * step];
                int sub = in[base + Math.max(0, i - r) * step];
                sa += (add >>> 24) - (sub >>> 24);
                sr += ((add >> 16) & 0xFF) - ((sub >> 16) & 0xFF);
                sg += ((add >> 8) & 0xFF) - ((sub >> 8) & 0xFF);
                sb += (add & 0xFF) - (sub & 0xFF);
            }
        }
    }
}
