package com.gathin.tvhome.design;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.RadialGradient;
import android.graphics.Shader;
import android.view.View;

/**
 * Scrim and vignette over the background: a flat {@code scrimColor} wash, or the same color as a
 * gradient from the bottom, top, left edge or the rim ({@code radial}), plus a dark vignette.
 * {@code breathe} pulses this view's alpha, which costs no redraw.
 */
final class ScrimView extends View {
    private final Paint paint = new Paint(Paint.DITHER_FLAG);
    private final Paint vignettePaint = new Paint(Paint.DITHER_FLAG);
    private final float scrim;
    private final int color;
    private final String gradient;
    private final float vignette;

    ScrimView(Context context, float scrim, int color, String gradient, float vignette) {
        super(context);
        this.scrim = Math.max(0f, Math.min(1f, scrim));
        this.color = color;
        this.gradient = gradient;
        this.vignette = Math.max(0f, Math.min(1f, vignette));
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
    }

    boolean empty() {
        return scrim <= 0f && vignette <= 0f;
    }

    @Override
    protected void onSizeChanged(int w, int h, int oldw, int oldh) {
        int full = Colors.withAlpha(color, scrim);
        int half = Colors.withAlpha(color, scrim * 0.45f);
        int none = Colors.withAlpha(color, 0f);
        int[] ramp = {full, half, none};
        float[] stops = {0f, 0.5f, 1f};
        Shader shader = null;
        if ("bottom".equals(gradient)) {
            shader = new LinearGradient(0, h, 0, 0, ramp, stops, Shader.TileMode.CLAMP);
        } else if ("top".equals(gradient)) {
            shader = new LinearGradient(0, 0, 0, h, ramp, stops, Shader.TileMode.CLAMP);
        } else if ("left".equals(gradient)) {
            shader = new LinearGradient(0, 0, w, 0, ramp, stops, Shader.TileMode.CLAMP);
        } else if ("radial".equals(gradient)) {
            shader = new RadialGradient(w / 2f, h / 2f, (float) Math.hypot(w, h) / 2f,
                    new int[]{none, half, full}, new float[]{0.25f, 0.7f, 1f}, Shader.TileMode.CLAMP);
        }
        paint.setShader(shader);
        if (shader == null) paint.setColor(full);
        if (vignette > 0f) {
            int edge = Colors.withAlpha(0xFF000000, vignette);
            vignettePaint.setShader(new RadialGradient(w / 2f, h / 2f, (float) Math.hypot(w, h) / 2f,
                    new int[]{0, 0, edge}, new float[]{0f, 0.45f, 1f}, Shader.TileMode.CLAMP));
        }
    }

    @Override
    protected void onDraw(Canvas canvas) {
        if (scrim > 0f) canvas.drawRect(0, 0, getWidth(), getHeight(), paint);
        if (vignette > 0f) canvas.drawRect(0, 0, getWidth(), getHeight(), vignettePaint);
    }
}
