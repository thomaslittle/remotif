package com.gathin.tvhome.design.widgets;

import android.animation.ValueAnimator;
import android.graphics.Canvas;
import android.view.View;
import android.view.animation.LinearInterpolator;

/**
 * A soft overlapping crossfade for rotating content: the outgoing item fades during the first
 * 60% while the incoming one fades in from 30% with a small rise. Instant when animations are
 * disabled.
 */
final class Crossfade {

    interface Painter {
        void paint(Canvas c);
    }

    private final View view;
    private final long durationMs;
    private ValueAnimator anim;
    private float t = 1f;

    Crossfade(View view, long durationMs) {
        this.view = view;
        this.durationMs = durationMs;
    }

    void start() {
        if (anim != null) anim.cancel();
        if (!ValueAnimator.areAnimatorsEnabled()) {
            t = 1f;
            view.invalidate();
            return;
        }
        t = 0f;
        anim = ValueAnimator.ofFloat(0f, 1f);
        anim.setDuration(durationMs);
        anim.setInterpolator(new LinearInterpolator());
        anim.addUpdateListener(a -> {
            t = (float) a.getAnimatedValue();
            view.invalidate();
        });
        anim.start();
    }

    void end() {
        if (anim != null) anim.end();
        t = 1f;
    }

    boolean running() {
        return t < 1f;
    }

    private static float ease(float x) {
        x = Math.max(0, Math.min(1, x));
        return x * x * (3 - 2 * x);
    }

    /** Draws previous then current content with the fade applied. */
    void draw(Canvas c, float w, float h, float rise, Painter previous, Painter current) {
        if (t >= 1f || previous == null) {
            current.paint(c);
            return;
        }
        float out = 1 - ease(t / 0.6f);
        float in = ease((t - 0.3f) / 0.7f);
        if (out > 0.001f) {
            int s = c.saveLayerAlpha(0, 0, w, h, Math.round(255 * out));
            c.translate(0, -(1 - out) * rise * 0.5f);
            previous.paint(c);
            c.restoreToCount(s);
        }
        if (in > 0.001f) {
            int s = c.saveLayerAlpha(0, 0, w, h, Math.round(255 * in));
            c.translate(0, (1 - in) * rise);
            current.paint(c);
            c.restoreToCount(s);
        }
    }
}
