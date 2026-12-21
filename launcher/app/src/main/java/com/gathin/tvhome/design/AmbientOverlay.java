package com.gathin.tvhome.design;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapShader;
import android.graphics.Canvas;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.PorterDuff;
import android.graphics.PorterDuffColorFilter;
import android.graphics.RadialGradient;
import android.graphics.RectF;
import android.graphics.Shader;
import android.view.View;

import java.util.ArrayList;
import java.util.List;
import java.util.Random;

/**
 * Lightweight ambient overlays drawn above the background and scrim, below widgets
 * (docs/designs.md "Motion"): starfield, grain, scanlines, aurora and fireflies. Each effect has
 * its own intensity; all of them advance on the shared ticker.
 */
final class AmbientOverlay extends View implements AmbientTicker.Listener {
    static boolean supports(String type) {
        return switch (type == null ? "" : type) {
            case "starfield", "grain", "scanlines", "aurora", "fireflies" -> true;
            default -> false;
        };
    }

    private final float unit;
    private final float speed;
    private final List<Effect> effects = new ArrayList<>();
    private final Random random = new Random(7);
    private double seconds;

    AmbientOverlay(Context context, float unit, float speed) {
        super(context);
        this.unit = unit;
        this.speed = speed;
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
    }

    /** Adds one effect; unknown types are ignored. {@code colors} feed aurora and fireflies. */
    void add(String type, float intensity, int[] colors) {
        if (!supports(type) || intensity <= 0f) return;
        for (Effect e : effects) if (e.type.equals(type)) return;
        effects.add(new Effect(type, Math.min(1f, intensity), colors));
    }

    boolean empty() {
        return effects.isEmpty();
    }

    @Override
    public void onTick(double seconds) {
        this.seconds = seconds * speed;
        invalidate();
    }

    @Override
    protected void onDraw(Canvas canvas) {
        int w = getWidth(), h = getHeight();
        if (w == 0 || h == 0) return;
        for (Effect e : effects) {
            switch (e.type) {
                case "starfield" -> starfield(canvas, e, w, h);
                case "grain" -> grain(canvas, e, w, h);
                case "scanlines" -> scanlines(canvas, e, w, h);
                case "aurora" -> aurora(canvas, e, w, h);
                case "fireflies" -> fireflies(canvas, e, w, h);
                default -> {
                }
            }
        }
    }

    private final class Effect {
        final String type;
        final float intensity;
        final int[] colors;
        final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
        float[] particles;
        Bitmap[] frames;
        BitmapShader[] shaders;
        Bitmap glow;
        RadialGradient[] blobs;
        final Matrix matrix = new Matrix();
        final RectF rect = new RectF();
        int lastFrame = -1;
        int frame;
        float offsetX, offsetY;

        Effect(String type, float intensity, int[] colors) {
            this.type = type;
            this.intensity = intensity;
            this.colors = colors;
        }
    }

    // ---- starfield: three parallax layers drifting left, each star twinkling -----------------

    private void starfield(Canvas canvas, Effect e, int w, int h) {
        int count = 240;
        if (e.particles == null) {
            e.particles = new float[count * 5];
            for (int i = 0; i < count; i++) {
                e.particles[i * 5] = random.nextFloat();
                e.particles[i * 5 + 1] = random.nextFloat();
                e.particles[i * 5 + 2] = 0.25f + 0.75f * (i % 3) / 2f;          // depth
                e.particles[i * 5 + 3] = random.nextFloat() * 6.283f;          // twinkle phase
                e.particles[i * 5 + 4] = 0.6f + random.nextFloat() * 1.3f;     // radius
            }
            e.paint.setColor(0xFFFFFFFF);
        }
        for (int i = 0; i < count; i++) {
            float depth = e.particles[i * 5 + 2];
            float x = e.particles[i * 5] - (float) (seconds * 0.0035 * depth);
            x -= (float) Math.floor(x);
            float y = e.particles[i * 5 + 1];
            float twinkle = 0.55f + 0.45f * (float) Math.sin(seconds * (0.8 + depth) + e.particles[i * 5 + 3]);
            e.paint.setAlpha(Math.round(255 * e.intensity * twinkle * (0.35f + 0.65f * depth)));
            canvas.drawCircle(x * w, y * h, e.particles[i * 5 + 4] * depth * unit * 1.6f, e.paint);
        }
    }

    // ---- grain: a few noise tiles, re-dealt about 12 times a second --------------------------

    private void grain(Canvas canvas, Effect e, int w, int h) {
        if (e.frames == null) {
            int size = 192;
            e.frames = new Bitmap[3];
            e.shaders = new BitmapShader[3];
            int[] pixels = new int[size * size];
            for (int f = 0; f < 3; f++) {
                for (int i = 0; i < pixels.length; i++) {
                    int v = random.nextBoolean() ? 255 : 0;
                    int a = random.nextInt(110);
                    pixels[i] = (a << 24) | (v << 16) | (v << 8) | v;
                }
                e.frames[f] = Bitmap.createBitmap(pixels, size, size, Bitmap.Config.ARGB_8888);
                e.shaders[f] = new BitmapShader(e.frames[f], Shader.TileMode.REPEAT, Shader.TileMode.REPEAT);
            }
        }
        int step = (int) (seconds * 12);
        if (step != e.lastFrame) {
            e.lastFrame = step;
            e.frame = random.nextInt(3);
            e.offsetX = random.nextInt(192);
            e.offsetY = random.nextInt(192);
        }
        e.matrix.setTranslate(e.offsetX, e.offsetY);
        BitmapShader shader = e.shaders[e.frame];
        shader.setLocalMatrix(e.matrix);
        e.paint.setShader(shader);
        e.paint.setAlpha(Math.round(255 * Math.min(1f, e.intensity * 0.9f)));
        canvas.drawRect(0, 0, w, h, e.paint);
    }

    // ---- scanlines: a fixed fine raster with a slow bright roll -------------------------------

    private void scanlines(Canvas canvas, Effect e, int w, int h) {
        if (e.shaders == null) {
            int period = Math.max(3, Math.round(4 * unit));
            int[] column = new int[period];
            for (int i = 0; i < period; i++) column[i] = i < (period + 1) / 2 ? 0xFF000000 : 0;
            Bitmap tile = Bitmap.createBitmap(column, 1, period, Bitmap.Config.ARGB_8888);
            e.frames = new Bitmap[]{tile};
            e.shaders = new BitmapShader[]{new BitmapShader(tile, Shader.TileMode.REPEAT, Shader.TileMode.REPEAT)};
        }
        e.paint.setShader(e.shaders[0]);
        e.paint.setAlpha(Math.round(255 * Math.min(1f, e.intensity * 0.9f)));
        canvas.drawRect(0, 0, w, h, e.paint);
        float band = h * 0.22f;
        float y = (float) ((seconds / 9.0) % 1.0) * (h + band) - band;
        // A soft-edged roll: a hard bright line reads as a panel fault on a real TV.
        Paint roll = e.paint;
        int peak = Math.round(255 * e.intensity * 0.10f) << 24 | 0x00FFFFFF;
        roll.setShader(new android.graphics.LinearGradient(0, y, 0, y + band,
                new int[]{0x00FFFFFF, peak, 0x00FFFFFF}, null, Shader.TileMode.CLAMP));
        roll.setAlpha(255);
        canvas.drawRect(0, y, w, y + band, roll);
        roll.setShader(null);
    }

    // ---- aurora: soft color fields wandering on Lissajous paths --------------------------------

    private void aurora(Canvas canvas, Effect e, int w, int h) {
        int[] palette = e.colors != null && e.colors.length > 0 ? e.colors
                : new int[]{0xFF35E6A0, 0xFF4F7BFF, 0xFFB45CFF};
        int count = Math.max(3, palette.length);
        if (e.blobs == null || e.blobs.length != count) {
            e.blobs = new RadialGradient[count];
            for (int i = 0; i < count; i++) {
                int c = palette[i % palette.length];
                e.blobs[i] = new RadialGradient(0, 0, 1f,
                        new int[]{Colors.withAlpha(c, 0.55f * e.intensity), Colors.withAlpha(c, 0.18f * e.intensity), Colors.withAlpha(c, 0f)},
                        new float[]{0f, 0.55f, 1f}, Shader.TileMode.CLAMP);
            }
            e.paint.setColor(0xFFFFFFFF);
        }
        for (int i = 0; i < count; i++) {
            double p = i * 2.1;
            float cx = w * (0.5f + 0.38f * (float) Math.sin(seconds * 0.045 * (1 + i * 0.3) + p));
            float cy = h * (0.32f + 0.22f * (float) Math.cos(seconds * 0.06 * (1 + i * 0.2) + p * 1.3));
            float r = w * (0.42f + 0.08f * (float) Math.sin(seconds * 0.08 + p));
            e.matrix.setScale(r * 1.5f, r * 0.62f);
            e.matrix.postRotate((float) (12 * Math.sin(seconds * 0.05 + p)));
            e.matrix.postTranslate(cx, cy);
            e.blobs[i].setLocalMatrix(e.matrix);
            e.paint.setShader(e.blobs[i]);
            canvas.drawRect(0, 0, w, h, e.paint);
        }
    }

    // ---- fireflies: drifting soft points that glow and fade ------------------------------------

    private void fireflies(Canvas canvas, Effect e, int w, int h) {
        int count = 34;
        if (e.particles == null) {
            e.particles = new float[count * 5];
            for (int i = 0; i < count; i++) {
                e.particles[i * 5] = random.nextFloat();
                e.particles[i * 5 + 1] = 0.25f + random.nextFloat() * 0.75f;
                e.particles[i * 5 + 2] = random.nextFloat() * 6.283f;
                e.particles[i * 5 + 3] = 0.5f + random.nextFloat();
                e.particles[i * 5 + 4] = 3f + random.nextFloat() * 5f;
            }
            int size = 64;
            e.glow = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
            Paint g = new Paint(Paint.ANTI_ALIAS_FLAG);
            g.setShader(new RadialGradient(size / 2f, size / 2f, size / 2f,
                    new int[]{0xFFFFFFFF, 0x66FFFFFF, 0x00FFFFFF}, new float[]{0f, 0.3f, 1f}, Shader.TileMode.CLAMP));
            new Canvas(e.glow).drawCircle(size / 2f, size / 2f, size / 2f, g);
            int color = e.colors != null && e.colors.length > 0 ? e.colors[0] : 0xFFFFE3A0;
            e.paint.setColorFilter(new PorterDuffColorFilter(color | 0xFF000000, PorterDuff.Mode.SRC_IN));
        }
        for (int i = 0; i < count; i++) {
            float phase = e.particles[i * 5 + 2];
            float rate = e.particles[i * 5 + 3];
            float x = e.particles[i * 5] + 0.04f * (float) Math.sin(seconds * 0.11 * rate + phase);
            float y = e.particles[i * 5 + 1] + 0.05f * (float) Math.cos(seconds * 0.09 * rate + phase * 1.7);
            float pulse = 0.5f + 0.5f * (float) Math.sin(seconds * 0.7 * rate + phase);
            float r = e.particles[i * 5 + 4] * unit * (2.2f + pulse);
            e.paint.setAlpha(Math.round(255 * Math.min(1f, e.intensity * 2.2f) * pulse * pulse));
            e.rect.set(x * w - r, y * h - r, x * w + r, y * h + r);
            canvas.drawBitmap(e.glow, null, e.rect, e.paint);
        }
    }
}
