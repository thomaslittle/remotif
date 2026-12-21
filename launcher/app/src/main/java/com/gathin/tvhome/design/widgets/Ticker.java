package com.gathin.tvhome.design.widgets;

import android.animation.ValueAnimator;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.Shader;
import android.view.Choreographer;
import android.view.View;

import java.util.ArrayList;
import java.util.List;

/**
 * A seamless horizontal marquee drawn directly on a canvas: no views, no layout passes per
 * frame. Advances with {@link Choreographer} at a constant speed; when the system disables
 * animations it pages through the items instead.
 */
final class Ticker implements Choreographer.FrameCallback {

    private final View view;
    private final float speed;
    private final float gap;
    private List<List<DataInk.Run>> items = new ArrayList<>();
    private float[] widths = new float[0];
    private float stripW;
    private float offset;
    private long lastNanos;
    private boolean running;
    private boolean animate = true;
    private int page;
    private final Paint sepPaint;
    private final float sepR;
    private Paint fadeL, fadeR;
    private float fadeW;

    /** @param speedPx pixels per second; {@code gap} the space around each separator dot. */
    Ticker(View view, float speedPx, float gap, int sepColor, float sepR) {
        this.view = view;
        this.speed = speedPx;
        this.gap = gap;
        this.sepPaint = DataInk.fill(sepColor);
        this.sepR = sepR;
    }

    void setItems(List<List<DataInk.Run>> next) {
        items = next;
        widths = new float[next.size()];
        float total = 0;
        for (int i = 0; i < next.size(); i++) {
            widths[i] = DataInk.width(next.get(i));
            total += widths[i] + gap;
        }
        stripW = total;
        if (stripW > 0) offset %= stripW;
        if (page >= items.size()) page = 0;
        view.invalidate();
    }

    boolean isEmpty() {
        return items.isEmpty();
    }

    /** Soft edges over a known opaque background. */
    void setEdgeFade(int background, float width, float x0, float x1) {
        if ((background >>> 24) == 0 || width <= 0) {
            fadeL = fadeR = null;
            return;
        }
        int clear = background & 0x00FFFFFF;
        fadeW = width;
        fadeL = new Paint();
        fadeL.setShader(new LinearGradient(x0, 0, x0 + width, 0, background, clear, Shader.TileMode.CLAMP));
        fadeR = new Paint();
        fadeR.setShader(new LinearGradient(x1 - width, 0, x1, 0, clear, background, Shader.TileMode.CLAMP));
    }

    void start() {
        animate = ValueAnimator.areAnimatorsEnabled();
        running = true;
        lastNanos = 0;
        Choreographer.getInstance().removeFrameCallback(this);
        if (animate) Choreographer.getInstance().postFrameCallback(this);
    }

    void stop() {
        running = false;
        Choreographer.getInstance().removeFrameCallback(this);
    }

    /** Static fallback: next item (called by the owner every few seconds when not animating). */
    void nextPage() {
        if (!animate && !items.isEmpty()) {
            page = (page + 1) % items.size();
            view.invalidate();
        }
    }

    boolean animating() {
        return animate;
    }

    @Override
    public void doFrame(long frameTimeNanos) {
        if (!running) return;
        if (lastNanos != 0 && stripW > 0) {
            float dt = Math.min(0.1f, (frameTimeNanos - lastNanos) / 1e9f);
            offset = (offset + speed * dt) % stripW;
        }
        lastNanos = frameTimeNanos;
        if (view.isShown() && !items.isEmpty()) view.invalidate();
        Choreographer.getInstance().postFrameCallback(this);
    }

    /** Draws the strip in [x0, x0 + w]; {@code top} is the line box top of the items. */
    void draw(Canvas c, float x0, float w, float top, float h) {
        if (items.isEmpty()) return;
        int save = c.save();
        c.clipRect(x0, 0, x0 + w, h);
        if (!animate) {
            List<DataInk.Run> item = items.get(page);
            DataInk.drawRuns(c, DataInk.width(item) > w ? DataInk.fitRuns(w, item) : item, x0, top);
        } else {
            int n = items.size();
            float x = x0 - offset;
            int i = 0;
            float sepY = sepCenter(top);
            // Always start at item 0 of the strip; the loop repeats the strip seamlessly.
            while (x < x0 + w) {
                int k = i % n;
                float iw = widths[k];
                if (x + iw >= x0) DataInk.drawRuns(c, items.get(k), x, top);
                x += iw;
                if (x + gap >= x0 && x < x0 + w) c.drawCircle(x + gap / 2f, sepY, sepR, sepPaint);
                x += gap;
                i++;
                if (i > 4 * n + 200) break;
            }
        }
        c.restoreToCount(save);
        if (fadeL != null && animate) {
            c.drawRect(x0, 0, x0 + fadeW, h, fadeL);
            c.drawRect(x0 + w - fadeW, 0, x0 + w, h, fadeR);
        }
    }

    private float sepCenter(float top) {
        Paint p = items.get(0).get(0).paint;
        return DataInk.baseline(p, top) - DataInk.capHeight(p) / 2f;
    }

    /** The label chip at the left of a ticker ("SERVICE ALERTS"), sign-style. */
    static final class Chip {
        final String text;
        final Paint textPaint, fill;
        final float w, h, radius, padX, lean;
        private final android.graphics.Path shape = new android.graphics.Path();

        /**
         * @param lean 0 for a rounded chip; otherwise a slanted plate whose bottom edge sits
         *             {@code lean × height} to the right of its top, like a design's shard boxes.
         */
        Chip(String text, com.gathin.tvhome.design.DesignContext.Font font, int fillColor, int textColor,
             float padX, float padY, float radius, float lean) {
            this.text = text;
            this.textPaint = DataInk.text(font, textColor);
            this.fill = DataInk.fill(fillColor);
            this.fill.setAntiAlias(true);
            this.padX = padX;
            this.radius = radius;
            this.lean = Math.max(0, lean);
            this.h = DataInk.lineHeight(textPaint) + padY * 2;
            this.w = DataInk.width(textPaint, text) + padX * 2 + this.lean * h;
        }

        void draw(Canvas c, float x, float cy) {
            float top = cy - h / 2f;
            float base = cy + DataInk.capHeight(textPaint) / 2f;
            if (lean <= 0) {
                c.drawRoundRect(x, top, x + w, top + h, radius, radius, fill);
                c.drawText(text, x + padX, base, textPaint);
                return;
            }
            float run = lean * h;
            shape.rewind();
            shape.moveTo(x, top);
            shape.lineTo(x + w - run, top);
            shape.lineTo(x + w, top + h);
            shape.lineTo(x + run, top + h);
            shape.close();
            c.drawPath(shape, fill);
            c.drawText(text, x + padX + run / 2f, base, textPaint);
        }
    }

    /** Black or white, whichever reads better on {@code color}. */
    static int contrast(int color) {
        double l = 0.2126 * ((color >> 16) & 255) + 0.7152 * ((color >> 8) & 255) + 0.0722 * (color & 255);
        return l > 150 ? 0xFF111111 : 0xFFFFFFFF;
    }
}
