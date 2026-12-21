package com.gathin.tvhome.design;

import android.animation.ValueAnimator;
import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.RadialGradient;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.drawable.Drawable;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.PathInterpolator;

/**
 * The launch stinger (docs/designs.md "Motion", {@code launch}). It draws in the design surface's
 * overlay, above every widget: {@code iris} expands a disc of the theme light from the selected
 * tile to fill the screen, with a crisp leading ring and an optional Remotif mark revealed at its
 * centre; {@code zoom} lifts the tile toward the viewer while the screen dims; {@code shatter}
 * breaks the tile into triangles that burst toward the viewer, tumbling to show their dark backs,
 * while a slanted dark panel sweeps across the screen. The app is started at about 70% so the
 * stinger hands off into the app's own opening rather than adding a wait.
 */
final class LaunchStinger extends Drawable {
    private final ViewGroup host;
    private final MotionSpec.LaunchSpec spec;
    private final int light;
    private final int ink;
    private final Drawable mark;
    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint ring = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint dim = new Paint();
    private final RectF tile = new RectF();
    private float progress;
    private ValueAnimator animator;
    private View lifted;
    private Shatter shatter;

    LaunchStinger(ViewGroup host, MotionSpec.LaunchSpec spec, int light, int ink, Drawable mark) {
        this.host = host;
        this.spec = spec;
        this.light = light;
        this.ink = ink;
        this.mark = mark;
        ring.setStyle(Paint.Style.STROKE);
    }

    /** Plays from {@code from} (the tile, in host coordinates), runs {@code launch} at ~70%. */
    void play(RectF from, View tileView, Runnable launch) {
        cancel();
        tile.set(from);
        lifted = tileView;
        if (spec.type.equals("shatter") && tileView != null) {
            shatter = Shatter.of(tileView, host);
            if (shatter != null) tileView.setAlpha(0f);
        }
        host.getOverlay().add(this);
        setBounds(0, 0, host.getWidth(), host.getHeight());
        animator = ValueAnimator.ofFloat(0f, 1f);
        animator.setDuration(spec.durationMs);
        // Quick start, long luxurious settle.
        animator.setInterpolator(new PathInterpolator(0.65f, 0f, 0.15f, 1f));
        final boolean[] launched = {false};
        animator.addUpdateListener(a -> {
            progress = (float) a.getAnimatedValue();
            if (spec.type.equals("zoom") && lifted != null) {
                float s = 1f + 0.22f * progress;
                lifted.setScaleX(s);
                lifted.setScaleY(s);
            }
            if (!launched[0] && a.getAnimatedFraction() >= 0.7f) {
                launched[0] = true;
                launch.run();
            }
            invalidateSelf();
        });
        animator.start();
    }

    /** Clears the stinger, e.g. when Home is shown again. */
    void cancel() {
        if (animator != null) {
            animator.cancel();
            animator = null;
        }
        if (lifted != null) {
            if (spec.type.equals("zoom")) {
                lifted.setScaleX(1f);
                lifted.setScaleY(1f);
            }
            lifted.setAlpha(1f);
            lifted = null;
        }
        if (shatter != null) {
            shatter.recycle();
            shatter = null;
        }
        progress = 0f;
        host.getOverlay().remove(this);
    }

    @Override
    public void draw(Canvas c) {
        if (progress <= 0f) return;
        float w = getBounds().width(), h = getBounds().height();
        if (spec.type.equals("zoom")) {
            dim.setColor(withAlpha(ink, Math.round(255 * Math.min(1f, progress * 1.15f))));
            c.drawRect(0, 0, w, h, dim);
            return;
        }
        if (spec.type.equals("shatter")) {
            drawShatter(c, w, h);
            return;
        }
        float cx = tile.centerX(), cy = tile.centerY();
        float far = (float) Math.hypot(Math.max(cx, w - cx), Math.max(cy, h - cy));
        float start = Math.min(tile.width(), tile.height()) * 0.5f;
        float r = start + (far - start) * progress;
        // Light at the leading edge, deepening toward the centre: the screen fills with warm dark.
        fill.setShader(new RadialGradient(cx, cy, Math.max(1f, r),
                new int[]{ink, mix(ink, light, 0.25f), mix(ink, light, 0.85f)},
                new float[]{0f, 0.72f, 1f}, Shader.TileMode.CLAMP));
        c.drawCircle(cx, cy, r, fill);
        ring.setColor(withAlpha(light, Math.round(255 * (1f - progress) * 0.9f)));
        ring.setStrokeWidth(Math.max(2f, 6f * (1f - progress)));
        c.drawCircle(cx, cy, r, ring);
        if (mark != null && progress > 0.35f) {
            float a = Math.min(1f, (progress - 0.35f) / 0.4f);
            int size = Math.round(Math.min(w, h) * 0.12f * (0.9f + 0.1f * a));
            int mx = Math.round(w / 2f - size / 2f), my = Math.round(h / 2f - size / 2f);
            mark.setBounds(mx, my, mx + size, my + size);
            mark.setAlpha(Math.round(255 * a));
            mark.draw(c);
        }
    }

    private final android.graphics.Path wipe = new android.graphics.Path();

    /**
     * Dim, then a slanted panel of the ink sweeping in from the right with a light leading edge,
     * then the shards on top. Without a snapshot (no tile) only the sweep plays.
     */
    private void drawShatter(Canvas c, float w, float h) {
        float p = progress;
        dim.setColor(withAlpha(ink, Math.round(150 * Math.min(1f, p / 0.45f))));
        c.drawRect(0, 0, w, h, dim);
        float sweep = smooth(Math.max(0f, Math.min(1f, (p - 0.12f) / 0.62f)));
        float slant = h * 0.42f;
        float edge = w + slant - (w + slant * 2f) * sweep;
        wipe.rewind();
        wipe.moveTo(edge + slant, 0);
        wipe.lineTo(w + slant * 2f, 0);
        wipe.lineTo(w + slant * 2f, h);
        wipe.lineTo(edge, h);
        wipe.close();
        fill.setShader(null);
        fill.setColor(ink | 0xFF000000);
        c.drawPath(wipe, fill);
        if (sweep > 0f && sweep < 1f) {
            ring.setColor(withAlpha(light, 230));
            ring.setStrokeWidth(Math.max(2f, h * 0.004f));
            c.drawLine(edge + slant, 0, edge, h, ring);
            ring.setColor(withAlpha(light, 60));
            ring.setStrokeWidth(h * 0.03f);
            c.drawLine(edge + slant + h * 0.02f, 0, edge + h * 0.02f, h, ring);
        }
        if (shatter != null) shatter.draw(c, p, light, ink);
    }

    private static float smooth(float t) {
        return t * t * t * (t * (t * 6f - 15f) + 10f);
    }

    /** The focused tile, snapshotted and cut into jittered triangles in its own coordinates. */
    private static final class Shatter {
        final android.graphics.Bitmap snapshot;
        final Paint texture = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
        final Paint back = new Paint(Paint.ANTI_ALIAS_FLAG);
        final Paint flash = new Paint(Paint.ANTI_ALIAS_FLAG);
        final android.graphics.Matrix toHost = new android.graphics.Matrix();
        final android.graphics.Path shape = new android.graphics.Path();
        Shards shards;

        private Shatter(android.graphics.Bitmap snapshot) {
            this.snapshot = snapshot;
        }

        static Shatter of(View tileView, ViewGroup host) {
            int tw = tileView.getWidth(), th = tileView.getHeight();
            if (tw <= 0 || th <= 0) return null;
            android.graphics.Bitmap bmp;
            try {
                bmp = android.graphics.Bitmap.createBitmap(tw, th, android.graphics.Bitmap.Config.ARGB_8888);
            } catch (OutOfMemoryError e) {
                return null;
            }
            tileView.draw(new Canvas(bmp));
            Shatter s = new Shatter(bmp);
            s.texture.setShader(new android.graphics.BitmapShader(bmp,
                    Shader.TileMode.CLAMP, Shader.TileMode.CLAMP));
            FocusMotion.hostMatrix(tileView, host, s.toHost);
            RectF area = new RectF(0, 0, tw, th);
            if (tileView instanceof FocusShape) {
                FocusShape fs = (FocusShape) tileView;
                if (fs.focusOutline(s.shape)) s.shape.computeBounds(area, true);
                else if (fs.focusShape(area) < 0) area.set(0, 0, tw, th);
            }
            if (s.shape.isEmpty()) s.shape.addRect(area, android.graphics.Path.Direction.CW);
            s.shards = new Shards(area, 90, 1f, 1f, 1.7f, 7);
            return s;
        }

        void draw(Canvas c, float p, int light, int ink) {
            c.save();
            c.concat(toHost);
            // The strike: the whole card flashes the light before it breaks.
            if (p < 0.1f) {
                c.save();
                c.clipPath(shape);
                c.drawBitmap(snapshot, 0, 0, null);
                flash.setColor(withAlpha(light, Math.round(200 * (1f - p / 0.1f))));
                c.drawPaint(flash);
                c.restore();
                c.restore();
                return;
            }
            back.setColor(mix(ink, light, 0.08f));
            shards.draw(c, (p - 0.1f) / 0.9f, texture, back, false);
            c.restore();
        }

        void recycle() {
            snapshot.recycle();
        }
    }

    private static int withAlpha(int color, int alpha) {
        return (color & 0x00FFFFFF) | (Math.max(0, Math.min(255, alpha)) << 24);
    }

    private static int mix(int a, int b, float t) {
        int ar = (a >> 16) & 0xFF, ag = (a >> 8) & 0xFF, ab = a & 0xFF;
        int br = (b >> 16) & 0xFF, bg = (b >> 8) & 0xFF, bb = b & 0xFF;
        return 0xFF000000 | (Math.round(ar + (br - ar) * t) << 16)
                | (Math.round(ag + (bg - ag) * t) << 8) | Math.round(ab + (bb - ab) * t);
    }

    @Override
    public void setAlpha(int alpha) {
    }

    @Override
    public void setColorFilter(ColorFilter colorFilter) {
    }

    @Override
    public int getOpacity() {
        return PixelFormat.TRANSLUCENT;
    }
}
