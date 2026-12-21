package com.gathin.tvhome.design;

import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapShader;
import android.graphics.Canvas;
import android.graphics.ColorMatrix;
import android.graphics.ColorMatrixColorFilter;
import android.graphics.LinearGradient;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Shader;
import android.view.View;
import android.view.animation.DecelerateInterpolator;

import java.util.List;

/**
 * The background layer (docs/designs.md "Backgrounds and sources"): a solid color, an angled
 * gradient, the time-of-day sky, or a rotating image fitted cover/contain/tile and cross-faded.
 * Image color treatments (tint, duotone, grayscale) are one color matrix on the bitmap paint.
 * Ken Burns and gradient drift run from the shared {@link AmbientTicker}.
 */
final class BackdropView extends View implements AmbientTicker.Listener {
    static final int SOLID = 0, GRADIENT = 1, SKY = 2, IMAGE = 3;
    private static final long FADE_MS = 1200L;
    private static final float[] SKY_STOPS = {0f, 0.55f, 1f};

    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG | Paint.DITHER_FLAG);
    private final Paint fill = new Paint(Paint.DITHER_FLAG);
    private final Matrix matrix = new Matrix();
    private final float unit;

    private int kind = SOLID;
    private int baseColor = 0xFF000000;
    private int[] gradientColors;
    private float angle = 180f;
    private String fit = "cover";
    private boolean kenburns, drift;
    private float speed = 1f, intensity = 0.6f;
    private LinearGradient gradient;
    private int[] skyColors;
    private LinearGradient sky;

    private Bitmap current, previous;
    private BitmapShader currentTile, previousTile;
    private float fade = 1f;
    private ValueAnimator fader;
    private double seconds;

    BackdropView(Context context, float unit) {
        super(context);
        this.unit = unit;
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        setWillNotDraw(false);
    }

    void solid(int color) {
        kind = SOLID;
        baseColor = color;
        invalidate();
    }

    /** CSS-style angle: 0 points up, 90 right, 180 down. */
    void gradient(List<Integer> colors, float angleDegrees) {
        kind = GRADIENT;
        gradientColors = new int[Math.max(2, colors.size())];
        for (int i = 0; i < gradientColors.length; i++) {
            gradientColors[i] = colors.isEmpty() ? 0xFF000000 : colors.get(Math.min(i, colors.size() - 1));
        }
        float[] stops = new float[gradientColors.length];
        for (int i = 0; i < stops.length; i++) stops[i] = i / (float) (stops.length - 1);
        // A unit-length gradient placed by its local matrix: angle and drift never reallocate it.
        gradient = new LinearGradient(-0.5f, 0, 0.5f, 0, gradientColors, stops, Shader.TileMode.CLAMP);
        angle = angleDegrees;
        invalidate();
    }

    void sky(int[] colors) {
        kind = SKY;
        if (skyColors != null && java.util.Arrays.equals(skyColors, colors)) return;
        skyColors = colors.clone();
        sky = null;
        invalidate();
    }

    void image(String fit, int placeholder) {
        kind = IMAGE;
        this.fit = fit == null ? "cover" : fit;
        baseColor = placeholder;
        invalidate();
    }

    void filters(Integer tint, List<Integer> duotone, boolean grayscale) {
        ColorMatrix m = new ColorMatrix();
        boolean any = false;
        if (grayscale) {
            m.setSaturation(0);
            any = true;
        }
        if (duotone != null && duotone.size() >= 2) {
            int dark = duotone.get(0), light = duotone.get(1);
            float[] row = new float[20];
            float[] lum = {0.2126f, 0.7152f, 0.0722f};
            int[] d = {(dark >> 16) & 0xFF, (dark >> 8) & 0xFF, dark & 0xFF};
            int[] l = {(light >> 16) & 0xFF, (light >> 8) & 0xFF, light & 0xFF};
            for (int c = 0; c < 3; c++) {
                float k = (l[c] - d[c]) / 255f;
                row[c * 5] = k * lum[0];
                row[c * 5 + 1] = k * lum[1];
                row[c * 5 + 2] = k * lum[2];
                row[c * 5 + 4] = d[c];
            }
            row[18] = 1f;
            m.postConcat(new ColorMatrix(row));
            any = true;
        }
        if (tint != null) {
            float a = (tint >>> 24) / 255f;
            float r = 1 - a + a * ((tint >> 16) & 0xFF) / 255f;
            float g = 1 - a + a * ((tint >> 8) & 0xFF) / 255f;
            float b = 1 - a + a * (tint & 0xFF) / 255f;
            ColorMatrix scale = new ColorMatrix();
            scale.setScale(r, g, b, 1f);
            m.postConcat(scale);
            any = true;
        }
        paint.setColorFilter(any ? new ColorMatrixColorFilter(m) : null);
        invalidate();
    }

    void ambient(boolean kenburns, boolean drift, float speed, float intensity) {
        this.kenburns = kenburns;
        this.drift = drift;
        this.speed = speed;
        this.intensity = intensity;
    }

    boolean animates() {
        return (kenburns && kind == IMAGE) || (drift && kind == GRADIENT);
    }

    /** Cross-fades to a new image; the first one fades in from the placeholder. */
    void show(Bitmap bitmap) {
        if (bitmap == null || bitmap == current) return;
        if (fader != null) fader.cancel();
        previous = current;
        previousTile = currentTile;
        current = bitmap;
        currentTile = "tile".equals(fit) ? new BitmapShader(bitmap, Shader.TileMode.REPEAT, Shader.TileMode.REPEAT) : null;
        fade = 0f;
        fader = ValueAnimator.ofFloat(0f, 1f).setDuration(FADE_MS);
        fader.setInterpolator(new DecelerateInterpolator(1.2f));
        fader.addUpdateListener(a -> {
            fade = (float) a.getAnimatedValue();
            invalidate();
        });
        fader.addListener(new android.animation.AnimatorListenerAdapter() {
            @Override
            public void onAnimationEnd(android.animation.Animator animation) {
                fade = 1f;
                previous = null;
                previousTile = null;
                invalidate();
            }
        });
        fader.start();
    }

    void stopFade() {
        if (fader != null) fader.end();
    }

    @Override
    public void onTick(double seconds) {
        this.seconds = seconds;
        if (animates()) invalidate();
    }

    @Override
    protected void onSizeChanged(int w, int h, int oldw, int oldh) {
        sky = null;
    }

    @Override
    protected void onDraw(Canvas canvas) {
        int w = getWidth(), h = getHeight();
        if (w == 0 || h == 0) return;
        switch (kind) {
            case GRADIENT -> drawGradient(canvas, w, h);
            case SKY -> drawSky(canvas, w, h);
            case IMAGE -> {
                canvas.drawColor(baseColor);
                if (previous != null && fade < 1f) drawImage(canvas, previous, previousTile, 255, w, h);
                if (current != null) drawImage(canvas, current, currentTile, Math.round(255 * fade), w, h);
            }
            default -> canvas.drawColor(baseColor);
        }
    }

    private void drawGradient(Canvas canvas, int w, int h) {
        if (gradient == null) return;
        double t = seconds * speed;
        float a = angle + (drift ? (float) (22 * intensity * Math.sin(t * 2 * Math.PI / 47)) : 0f);
        double rad = Math.toRadians(a);
        // CSS gradient line length, so the end colors sit exactly in the corners.
        float length = (float) (Math.abs(w * Math.sin(rad)) + Math.abs(h * Math.cos(rad)));
        float shift = drift ? (float) (0.12 * intensity * length * Math.sin(t * 2 * Math.PI / 37)) : 0f;
        matrix.reset();
        matrix.setScale(length, length);
        matrix.postTranslate(shift, 0);
        matrix.postRotate(a - 90f);
        matrix.postTranslate(w / 2f, h / 2f);
        gradient.setLocalMatrix(matrix);
        fill.setShader(gradient);
        canvas.drawRect(0, 0, w, h, fill);
    }

    private void drawSky(Canvas canvas, int w, int h) {
        if (skyColors == null) return;
        if (sky == null) sky = new LinearGradient(0, 0, 0, h, skyColors, SKY_STOPS, Shader.TileMode.CLAMP);
        fill.setShader(sky);
        canvas.drawRect(0, 0, w, h, fill);
    }

    private void drawImage(Canvas canvas, Bitmap bitmap, BitmapShader tile, int alpha, int w, int h) {
        int bw = bitmap.getWidth(), bh = bitmap.getHeight();
        if (bw == 0 || bh == 0) return;
        double t = seconds * speed;
        float zoom = 1f, panX = 0f, panY = 0f;
        if (kenburns) {
            zoom = 1f + 0.12f * intensity * (float) (0.55 + 0.45 * Math.sin(t * 2 * Math.PI / 41));
            panX = (float) Math.sin(t * 2 * Math.PI / 53);
            panY = (float) Math.cos(t * 2 * Math.PI / 67);
        }
        paint.setAlpha(alpha);
        if (tile != null) {
            matrix.reset();
            matrix.setScale(unit * zoom, unit * zoom);
            matrix.postTranslate(panX * bw * unit, panY * bh * unit);
            tile.setLocalMatrix(matrix);
            paint.setShader(tile);
            canvas.drawRect(0, 0, w, h, paint);
            paint.setShader(null);
            return;
        }
        float scale = "contain".equals(fit) ? Math.min(w / (float) bw, h / (float) bh)
                : Math.max(w / (float) bw, h / (float) bh);
        scale *= zoom;
        float dw = bw * scale, dh = bh * scale;
        // Pan only within the overflow, so no edge ever shows.
        float x = (w - dw) / 2f + panX * Math.max(0, dw - w) / 2f;
        float y = (h - dh) / 2f + panY * Math.max(0, dh - h) / 2f;
        matrix.reset();
        matrix.setScale(scale, scale);
        matrix.postTranslate(x, y);
        canvas.drawBitmap(bitmap, matrix, paint);
    }
}
