package com.gathin.tvhome.design;

import android.animation.TimeAnimator;
import android.app.Activity;
import android.graphics.Bitmap;
import android.graphics.BitmapShader;
import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.CornerPathEffect;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.RenderEffect;
import android.graphics.Shader;
import android.graphics.drawable.Drawable;
import android.util.Log;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;

/**
 * One open detail window and its transition (docs/designs.md "Detail windows"). It sits above the
 * design surface, in the surface's parent, so the camera dolly and tilt can move the whole Home
 * (one GPU layer transform) while the window and the flying shards stay in screen space.
 *
 * <p>One clock drives everything: {@code p} runs 0 to 1 in real time over {@code durationMs}
 * (not scaled by the TV's animator scale), Back runs it home over {@code closeMs}, so closing is
 * the exact reverse. Per frame only view properties, canvas transforms and a blur radius change;
 * the Home and card copies ({@link DetailCapture}) are taken once and recycled on close. The
 * transition starts on the frame after OK and picks each copy up as it arrives.
 */
final class DetailLayer extends FrameLayout {
    private static final String TAG = "RemotifDetail";

    interface Listener {
        /** The window is fully closed and removed; give focus back. */
        void closed();
    }

    private final View surface;
    private final DetailSpec.Transition t;
    private final DetailSpec.Window w;
    private final DetailLook look;
    private final float unit;
    private final Listener listener;
    private final int ink;
    private final int flashColor;
    private final boolean cameraAllowed;

    /** Card outline in this layer's coordinates (= the surface's, untransformed). */
    private final Path card = new Path();
    private final Path cardNow = new Path();
    private final RectF cardBounds = new RectF();
    private final Rect cardRect = new Rect();
    /** The Home and card copies; owned by this layer, released when it closes. */
    private final DetailCapture capture;
    /** Whether the copies were taken ahead (while the card was focused). */
    private final boolean warm;
    /** Uptime of the OK key, for the "first frame" measure. */
    private final long okAt;
    /** A quarter-size copy of the Home, blurred once: the backdrop while the window is open. */
    private Bitmap home;
    private long homeAt;
    private final View backdrop;
    private Shards shards;
    private final Paint texture = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
    private final Paint back = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint hole = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Matrix surfaceMatrix = new Matrix();

    final FrameLayout window;
    private final FrameLayout body;
    private TimeAnimator clock;
    private float p;
    private int direction;
    private long lastFrame = -1;
    private boolean ready;
    private boolean closing;

    boolean closing() {
        return closing;
    }
    private Runnable afterClose;
    private final android.animation.TimeInterpolator windowEase;
    private int frames;
    private long startedAt;

    DetailLayer(Activity activity, View surface, DetailSpec spec, DetailLook look, String title,
                Path cardOutline, View content, boolean cameraAllowed, DetailCapture capture, boolean warm, long okAt,
                Listener listener) {
        super(activity);
        this.capture = capture;
        this.warm = warm;
        this.okAt = okAt;
        this.surface = surface;
        this.t = spec.transition;
        this.w = spec.window;
        this.look = look;
        this.unit = look.unit;
        this.listener = listener;
        this.cameraAllowed = cameraAllowed;
        this.ink = look.panel | 0xFF000000;
        this.flashColor = look.flash;
        setClipChildren(false);
        setWillNotDraw(false);
        setFocusable(false);
        setDescendantFocusability(FOCUS_BLOCK_DESCENDANTS);
        card.set(cardOutline);
        card.computeBounds(cardBounds, true);
        windowEase = FocusMotion.sheenEasing(t.easing.equals("back-out") ? "cubic-out" : t.easing);
        back.setColor(mix(ink, look.accent, 0.1f));
        hole.setColor(withAlpha(ink, 255));

        backdrop = new View(activity) {
            private final Paint bmp = new Paint(Paint.FILTER_BITMAP_FLAG);
            private final Rect dst = new Rect();

            @Override
            protected void onDraw(Canvas c) {
                if (home == null) return;
                dst.set(0, 0, getWidth(), getHeight());
                c.drawBitmap(home, null, dst, bmp);
            }
        };
        backdrop.setAlpha(0f);
        addView(backdrop, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        window = new FrameLayout(activity);
        window.setClipChildren(false);
        window.setBackground(new Frame());
        int ww = Math.round(w.w * unit), wh = Math.round(w.h * unit);
        LayoutParams lp = new LayoutParams(ww, wh);
        lp.leftMargin = Math.round(w.x * unit);
        lp.topMargin = Math.round(w.y * unit);
        addView(window, lp);
        float pad = w.padding * unit;
        float headerH = w.header.equals("none") ? 0 : 64 * unit;
        boolean fullBleed = content instanceof FullBleed;
        if (!fullBleed && !w.header.equals("none")) {
            HeaderView header = new HeaderView(activity, title);
            LayoutParams hp = new LayoutParams(ww, Math.round(headerH + pad));
            window.addView(header, hp);
        }
        if (fullBleed) {
            // A full-bleed map fills the authored window and clips itself to the
            // same parallelogram the frame draws, so it reads as one canvas.
            ((FullBleed) content).setWindowShape(w.shape, w.slant, w.radius);
            window.setClipChildren(true);
            window.setClipToOutline(true);
            window.setOutlineProvider(new android.view.ViewOutlineProvider() {
                @Override public void getOutline(android.view.View v, android.graphics.Outline o) {
                    android.graphics.Path p = new android.graphics.Path();
                    float sh = w.shape.equals("slant") ? w.slant * v.getHeight() : 0f;
                    float l = Math.max(0, -sh), r = v.getWidth() - Math.max(0, sh);
                    p.moveTo(l, 0);
                    p.lineTo(r, 0);
                    p.lineTo(r + sh, v.getHeight());
                    p.lineTo(l + sh, v.getHeight());
                    p.close();
                    o.setConvexPath(p);
                }
            });
            body = new FrameLayout(activity);
            body.setClipChildren(false);
            window.addView(body, new LayoutParams(ww, wh));
            body.addView(content, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        } else {
            body = new FrameLayout(activity);
            body.setClipChildren(false);
            LayoutParams bp = new LayoutParams(Math.round(ww - pad * 2 - Math.abs(w.slant) * wh),
                    Math.round(wh - pad * 2 - headerH));
            bp.leftMargin = Math.round(pad + Math.max(0, w.slant) * wh * 0.5f);
            bp.topMargin = Math.round(pad + headerH);
            window.addView(body, bp);
            body.addView(content, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        }
        window.setPivotX(ww * 0.5f);
        window.setPivotY(wh * 0.5f);
        window.setCameraDistance(2400 * unit * getResources().getDisplayMetrics().densityDpi / 72f);
        window.setAlpha(0f);
    }

    View body() {
        return body;
    }

    // ---- open / close -------------------------------------------------------------------------

    /**
     * Starts on the next frame: the flash and dim need nothing, and the Home and card copies (taken
     * ahead while the card was focused, else just now) join the moment each arrives.
     */
    void open() {
        capture.listen(this::captured);
        begin();
    }

    /** A copy arrived: the card becomes the shards' texture, the blurred Home the backdrop. */
    private void captured() {
        if (closing) return;
        if (shards == null && capture.card != null) {
            BitmapShader shader = new BitmapShader(capture.card, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP);
            Matrix m = new Matrix();
            m.setTranslate(capture.cardRect.left, capture.cardRect.top);
            shader.setLocalMatrix(m);
            texture.setShader(shader);
            cardRect.set(capture.cardRect);
            shards = new Shards(new RectF(cardRect), t.shards, t.type.equals("dissolve") ? 0f : t.burst, t.spin, t.growth, 7);
        }
        if (home == null && capture.home != null) {
            home = capture.home;
            homeAt = android.os.SystemClock.uptimeMillis();
            backdrop.invalidate();
        }
        Log.i(TAG, "copies ready " + (android.os.SystemClock.uptimeMillis() - okAt) + "ms after OK ("
                + (warm ? "taken ahead" : "taken at OK") + "): home " + (home != null) + ", card " + (shards != null));
    }

    /** Runs when the opening transition actually starts (after the data and captures are ready). */
    Runnable onBegin;

    private void begin() {
        ready = true;
        if (onBegin != null) onBegin.run();
        startedAt = android.os.SystemClock.uptimeMillis();
        frames = 0;
        Log.i(TAG, "open " + t.type + " " + t.durationMs + "ms shards=" + (shards == null ? 0 : shards.shards.size())
                + " dolly=" + t.dolly + " tilt=" + t.tilt);
        window.setAlpha(0f);
        if (t.type.equals("none")) {
            p = 1f;
            apply();
            settle();
            return;
        }
        window.setLayerType(LAYER_TYPE_HARDWARE, null);
        run(1);
    }

    boolean isClosing() {
        return closing;
    }

    /** Back: plays the transition in reverse, then removes everything. */
    void close(Runnable after) {
        if (closing) return;
        closing = true;
        afterClose = after;
        Log.i(TAG, "close from p=" + p);
        if (!ready || t.type.equals("none")) {
            finish();
            return;
        }
        window.setLayerType(LAYER_TYPE_HARDWARE, null);
        run(-1);
    }

    /** Immediate teardown (Home stopped): no animation. */
    void dismiss() {
        closing = true;
        finish();
    }

    private void run(int dir) {
        direction = dir;
        if (clock != null) clock.cancel();
        lastFrame = -1;
        clock = new TimeAnimator();
        clock.setTimeListener((anim, total, delta) -> {
            long now = android.os.SystemClock.uptimeMillis();
            // Real time, but never jump more than two frames after a stall, so nothing is skipped.
            long dt = lastFrame < 0 ? 16 : Math.min(34, now - lastFrame);
            lastFrame = now;
            float span = direction > 0 ? t.durationMs : t.closeMs;
            p = Math.max(0f, Math.min(1f, p + direction * dt / span));
            frames++;
            if (frames == 1 && direction > 0) {
                Log.i(TAG, "first frame " + (now - okAt) + "ms after OK (copies " + (warm ? "taken ahead" : "taken at OK") + ")");
            }
            apply();
            if (direction > 0 && p >= 1f) {
                anim.cancel();
                long ms = android.os.SystemClock.uptimeMillis() - startedAt;
                Log.i(TAG, "settled in " + ms + "ms, " + frames + " frames (" + Math.round(frames * 1000f / Math.max(1, ms)) + " fps)");
                settle();
            } else if (direction < 0 && p <= 0f) {
                anim.cancel();
                finish();
            }
        });
        clock.start();
    }

    private void settle() {
        window.setLayerType(LAYER_TYPE_NONE, null);
    }

    private void finish() {
        if (clock != null) clock.cancel();
        clock = null;
        resetSurface();
        texture.setShader(null);
        shards = null;
        home = null;
        capture.release();
        if (getParent() instanceof ViewGroup) ((ViewGroup) getParent()).removeView(this);
        removeAllViews();
        Log.i(TAG, "closed");
        if (afterClose != null) afterClose.run();
        listener.closed();
    }

    private void resetSurface() {
        surface.setAlpha(1f);
        surface.setScaleX(1f);
        surface.setScaleY(1f);
        surface.setRotationY(0f);
        surface.setLayerType(LAYER_TYPE_NONE, null);
    }

    // ---- one frame ----------------------------------------------------------------------------

    private float flashEnd() {
        return t.flash == null ? 0f : Math.min(0.3f, t.flashMs / (float) Math.max(1, t.durationMs));
    }

    private void apply() {
        // Camera: dolly in toward the card and turn about Y, strong ease-out.
        float cam = cubicOut(p);
        if (cameraAllowed && (t.dolly > 0f || t.tilt != 0f)) {
            if (surface.getLayerType() != LAYER_TYPE_HARDWARE) surface.setLayerType(LAYER_TYPE_HARDWARE, null);
            surface.setPivotX(cardBounds.centerX());
            surface.setPivotY(cardBounds.centerY());
            surface.setCameraDistance(1800 * unit * getResources().getDisplayMetrics().densityDpi / 72f);
            float s = 1f + t.dolly * cam;
            surface.setScaleX(s);
            surface.setScaleY(s);
            surface.setRotationY(t.tilt * cam);
            backdrop.setPivotX(cardBounds.centerX());
            backdrop.setPivotY(cardBounds.centerY());
            backdrop.setCameraDistance(surface.getCameraDistance());
            backdrop.setScaleX(s);
            backdrop.setScaleY(s);
            backdrop.setRotationY(t.tilt * cam);
        }
        // The blurred copy fades in over the live Home: blurred once, then only composited.
        // Once it covers the screen the live Home stops drawing (alpha 0 keeps its focus and state).
        if (home != null) {
            // Fades in over 180 ms from when it arrives, and is full by p = 0.3 at the earliest.
            float b = smooth(Math.min(1f, Math.min(p / 0.3f,
                    (android.os.SystemClock.uptimeMillis() - homeAt) / 180f)));
            backdrop.setAlpha(b);
            surface.setAlpha(b >= 1f ? 0f : 1f);
        }
        // Window: arrives from the back (or the card, a side, a flip) with the design's easing.
        float wp = Math.max(0f, Math.min(1f, (p - t.windowAt) / Math.max(0.05f, 1f - t.windowAt)));
        float e = windowEase.getInterpolation(wp);
        if (t.easing.equals("back-out")) e = backOut(wp);
        float ww = window.getWidth() > 0 ? window.getWidth() : w.w * unit;
        float wh = window.getHeight() > 0 ? window.getHeight() : w.h * unit;
        float wx = w.x * unit, wy = w.y * unit;
        float alpha = Math.min(1f, wp * 2.6f);
        float scale = 1f, tx = 0f, ty = 0f, ry = w.tiltY, rx = w.tiltX;
        switch (t.type) {
            case "slide" -> {
                float far = 0.55f * Math.max(getWidth(), ww);
                switch (t.from) {
                    case "left" -> tx = -far * (1f - e);
                    case "top" -> ty = -far * (1f - e);
                    case "bottom" -> ty = far * (1f - e);
                    default -> tx = far * (1f - e);
                }
            }
            case "fade" -> scale = 0.97f + 0.03f * e;
            case "flip" -> ry = w.tiltY + t.startTilt * (1f - e);
            case "none" -> {
            }
            default -> {
                if (t.from.equals("card") && !cardBounds.isEmpty()) {
                    float s0 = Math.max(0.05f, Math.min(cardBounds.width() / ww, cardBounds.height() / wh));
                    scale = s0 + (1f - s0) * e;
                    tx = (cardBounds.centerX() - (wx + ww / 2f)) * (1f - e);
                    ty = (cardBounds.centerY() - (wy + wh / 2f)) * (1f - e);
                } else {
                    scale = t.startScale + (1f - t.startScale) * e;
                    ry = w.tiltY + t.startTilt * (1f - e);
                }
            }
        }
        // Just above zero from the third frame, so the window's layer is built before it shows.
        window.setAlpha(t.type.equals("none") ? 1f : frames >= 3 ? Math.max(0.004f, alpha) : alpha);
        window.setScaleX(scale);
        window.setScaleY(scale);
        window.setTranslationX(tx);
        window.setTranslationY(ty);
        window.setRotationY(ry);
        window.setRotationX(rx);
        invalidate();
    }

    @Override
    protected void dispatchDraw(Canvas c) {
        if (!ready) return;
        float w0 = getWidth(), h0 = getHeight();
        // Dim the Home, and empty the card's place once it breaks.
        float d = smooth(Math.min(1f, p / 0.5f));
        fill.setShader(null);
        fill.setColor(withAlpha(ink, Math.round(255 * t.dim * d)));
        c.drawRect(0, 0, w0, h0, fill);
        float fe = flashEnd();
        float sp = shards == null ? 0f : Math.max(0f, Math.min(1f, (p - fe) / Math.max(0.05f, 0.85f - fe)));
        if (shards != null && p > 0f) {
            surfaceMatrix.set(surface.getMatrix());
            surfaceMatrix.postTranslate(surface.getLeft() - getLeft(), surface.getTop() - getTop());
            card.transform(surfaceMatrix, cardNow);
            hole.setAlpha(Math.round(255 * Math.min(1f, sp * 5f) * 0.92f));
            c.drawPath(cardNow, hole);
        }
        super.dispatchDraw(c);
        if (shards != null && p > 0f) {
            if (p < fe || (sp <= 0f)) {
                // The strike: the card lights up before it breaks.
                texture.setAlpha(255);
                c.save();
                c.clipRect(cardRect);
                c.drawRect(cardRect.left, cardRect.top, cardRect.right, cardRect.bottom, texture);
                c.restore();
            } else {
                shards.draw(c, sp, texture, back, t.type.equals("dissolve"));
            }
        }
        if (flashColor != 0 && p > 0f && p < fe * 2.2f) {
            float q = p / Math.max(0.001f, fe);
            float a = q < 0.35f ? q / 0.35f : Math.max(0f, 1f - (q - 0.35f) / 1.85f);
            fill.setColor(withAlpha(flashColor, Math.round(255 * t.flashOpacity * a)));
            c.save();
            c.clipPath(card);
            c.drawPaint(fill);
            c.restore();
            // A white core on the strike.
            fill.setColor(withAlpha(0xFFFFFFFF, Math.round(200 * t.flashOpacity * a * a)));
            c.save();
            c.clipPath(card);
            c.drawPaint(fill);
            c.restore();
        }
    }

    // ---- window frame -------------------------------------------------------------------------

    /** The window's panel: the design's shape, slant, radius, glass color, border and accent rule. */
    private final class Frame extends Drawable {
        private final Paint bg = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint stroke = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint rule = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path shape = new Path();
        private final Path accent = new Path();

        @Override
        protected void onBoundsChange(Rect b) {
            shape.rewind();
            accent.rewind();
            float s = w.shape.equals("slant") ? w.slant * b.height() : 0f;
            float l = b.left + Math.max(0, -s), r = b.right - Math.max(0, s);
            // Parallelogram: the bottom edge shifted by the slant.
            shape.moveTo(l, b.top);
            shape.lineTo(r, b.top);
            shape.lineTo(r + s, b.bottom);
            shape.lineTo(l + s, b.bottom);
            shape.close();
            accent.moveTo(l + 2 * unit, b.top + 1.5f * unit);
            accent.lineTo(l + Math.min(220 * unit, (r - l) * 0.3f), b.top + 1.5f * unit);
        }

        @Override
        public void draw(Canvas c) {
            float radius = w.radius >= 0 ? w.radius * unit : 0f;
            bg.setPathEffect(radius > 0 ? new CornerPathEffect(radius) : null);
            stroke.setPathEffect(bg.getPathEffect());
            bg.setColor(withAlpha(look.panel, Math.round(255 * w.opacity * ((look.panel >>> 24) / 255f))));
            c.drawPath(shape, bg);
            if (w.borderWidth > 0) {
                stroke.setStyle(Paint.Style.STROKE);
                stroke.setStrokeWidth(w.borderWidth * unit);
                stroke.setColor(look.border);
                c.drawPath(shape, stroke);
            }
            if (w.accentBar) {
                rule.setStyle(Paint.Style.STROKE);
                rule.setStrokeWidth(4 * unit);
                rule.setColor(look.accent);
                c.drawPath(accent, rule);
            }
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

    /** Title row: plain text in the title font, or a filled tag like the design's own card labels. */
    private final class HeaderView extends View {
        private final String title;
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path tag = new Path();

        HeaderView(android.content.Context context, String title) {
            super(context);
            this.title = title;
        }

        @Override
        protected void onDraw(Canvas c) {
            float pad = w.padding * unit;
            float x = pad + (w.shape.equals("slant") ? Math.max(0, -w.slant) * 0 : 0);
            float base = pad + 44 * unit;
            DesignContext.Font f = look.title;
            paint.setTypeface(f.typeface);
            paint.setLetterSpacing(f.tracking);
            String text = f.apply(title);
            if (w.header.equals("tag")) {
                paint.setTextSize(26 * unit);
                float tw = paint.measureText(text);
                float h = 40 * unit, top = base - 30 * unit, sl = 8 * unit;
                tag.rewind();
                tag.moveTo(x, top);
                tag.lineTo(x + tw + 34 * unit, top);
                tag.lineTo(x + tw + 34 * unit + sl, top + h);
                tag.lineTo(x + sl, top + h);
                tag.close();
                paint.setColor(look.tagColor);
                c.drawPath(tag, paint);
                paint.setColor(look.tagInk);
                c.drawText(text, x + 17 * unit + sl * 0.5f, base, paint);
            } else {
                paint.setTextSize(Math.min(f.sizePx, 46 * unit));
                paint.setColor(look.text);
                c.drawText(text, x, base, paint);
            }
        }
    }

    // ---- math ---------------------------------------------------------------------------------

    private static float smooth(float t) {
        return t * t * (3f - 2f * t);
    }

    private static float cubicOut(float t) {
        float u = 1f - t;
        return 1f - u * u * u;
    }

    private static float backOut(float t) {
        float c1 = 1.2f, c3 = c1 + 1f, u = t - 1f;
        return 1f + c3 * u * u * u + c1 * u * u;
    }

    static int withAlpha(int color, int alpha) {
        return (color & 0x00FFFFFF) | (Math.max(0, Math.min(255, alpha)) << 24);
    }

    static int mix(int a, int b, float t) {
        int ar = (a >> 16) & 0xFF, ag = (a >> 8) & 0xFF, ab = a & 0xFF;
        int br = (b >> 16) & 0xFF, bg = (b >> 8) & 0xFF, bb = b & 0xFF;
        return 0xFF000000 | (Math.round(ar + (br - ar) * t) << 16)
                | (Math.round(ag + (bg - ag) * t) << 8) | Math.round(ab + (bb - ab) * t);
    }
}
