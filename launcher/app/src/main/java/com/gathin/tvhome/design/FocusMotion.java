package com.gathin.tvhome.design;

import android.animation.ValueAnimator;
import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Outline;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.RectF;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.LayerDrawable;
import android.os.Build;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewOutlineProvider;
import android.view.ViewParent;
import android.view.ViewTreeObserver;
import android.view.animation.DecelerateInterpolator;
import android.view.animation.OvershootInterpolator;
import android.widget.TextView;

import com.gathin.tvhome.R;

import java.util.ArrayList;
import java.util.List;

/**
 * Focus motion for design tiles (docs/designs.md "Motion", {@code focus}). One state object per
 * tile, kept in a view tag so rebinding a recycled tile never stacks listeners. Effects that reach
 * outside a tile (glow, outline, underline) are drawn in the design surface's overlay and follow
 * the tile's bounds mapped through every ancestor transform, so no widget, panel or grid edge can
 * cut them off.
 */
final class FocusMotion {
    private final MotionSpec.FocusSpec spec;
    private final int color;
    /** {@code console}: the border's colour. */
    private final int borderColor;
    private final float unit;

    FocusMotion(MotionSpec.FocusSpec spec, int color, int borderColor, float unit) {
        this.spec = spec;
        this.color = color;
        this.borderColor = borderColor;
        this.unit = unit;
    }

    void attach(View tile, int ink, int fill) {
        Object tag = tile.getTag(R.id.design_focus_state);
        if (tag instanceof State) {
            ((State) tag).ink = ink;
            ((State) tag).fill = fill;
            return;
        }
        State state = new State(tile, ink, fill);
        tile.setTag(R.id.design_focus_state, state);
        View.OnFocusChangeListener previous = tile.getOnFocusChangeListener();
        tile.setOnFocusChangeListener((v, hasFocus) -> {
            if (previous != null) previous.onFocusChange(v, hasFocus);
            state.focus(hasFocus);
        });
        if (tile.isFocused()) state.focus(true);
    }

    private final class State {
        final View tile;
        int ink, fill;
        ValueAnimator animator;
        float progress;
        Decor decor;
        Sweep sweep;
        List<TextView> texts;
        int[] textColors;
        ViewTreeObserver.OnPreDrawListener follower;
        /** The tile's own corner radius, read before any focus drawable wraps its background. */
        final float radius;
        /** Custom-drawn tiles draw invert/fill themselves. */
        final java.util.function.Consumer<Float> invert;
        boolean unclipped;

        State(View tile, int ink, int fill) {
            this.tile = tile;
            this.ink = ink;
            this.fill = fill;
            this.radius = radiusOf(tile.getBackground());
            this.invert = invertSetter(tile);
        }

        void focus(boolean on) {
            String type = spec.type;
            if (on) prepare(type);
            if (animator != null) animator.cancel();
            animator = ValueAnimator.ofFloat(progress, on ? 1f : 0f);
            animator.setDuration(Math.max(1, spec.durationMs));
            animator.setInterpolator(on && (type.equals("lift") || type.equals("tilt"))
                    ? new OvershootInterpolator(1.2f)
                    : on && type.equals("glow") ? new OvershootInterpolator(0.9f)
                    : type.equals("console") ? new android.view.animation.PathInterpolator(0.2f, 0f, 0f, 1f)
                    : new DecelerateInterpolator(1.4f));
            animator.addUpdateListener(a -> {
                progress = (float) a.getAnimatedValue();
                apply(type, progress);
            });
            animator.addListener(new android.animation.AnimatorListenerAdapter() {
                @Override
                public void onAnimationEnd(android.animation.Animator animation) {
                    if (!on && progress <= 0.001f) release();
                }
            });
            animator.start();
            if (type.equals("console") && decor != null) {
                // "once": one sweep per focus gain; leaving focus lets it finish under the fade.
                if (on) decor.playSheen();
                else if (!"once".equals(spec.sheenRepeat)) decor.stopSheen();
            }
            if (type.equals("spotlight")) spotlight(on);
        }

        void prepare(String type) {
            if (!unclipped) {
                unclipped = true;
                unclipAncestors(tile);
            }
            switch (type) {
                case "glow", "outline", "underline", "console" -> {
                    if (decor == null) decor = new Decor(type);
                    if (decor.host == null) {
                        decor.host = overlayHost(tile);
                        if (decor.host != null) decor.host.getOverlay().add(decor);
                    }
                    if (follower == null) {
                        follower = () -> {
                            decor.follow(tile);
                            return true;
                        };
                        tile.getViewTreeObserver().addOnPreDrawListener(follower);
                    }
                    decor.follow(tile);
                }
                case "fill", "invert" -> {
                    if (invert != null) return;
                    if (sweep == null) {
                        sweep = new Sweep(radius);
                        sweep.full = type.equals("invert");
                        Drawable bg = tile.getBackground();
                        tile.setBackground(bg == null ? sweep : new LayerDrawable(new Drawable[]{bg, sweep}));
                    }
                    captureTexts();
                }
                case "lift", "tilt" -> {
                    if (tile.getBackground() == null) {
                        // A shadow needs an outline even on a transparent tile. Use the tile's
                        // real shape (a circle under a round icon), never a square behind it.
                        tile.setOutlineProvider(new ViewOutlineProvider() {
                            @Override
                            public void getOutline(View view, Outline outline) {
                                android.graphics.RectF r = new android.graphics.RectF();
                                float radius = view instanceof FocusShape ? ((FocusShape) view).focusShape(r) : -1f;
                                if (radius < 0) {
                                    outline.setRoundRect(0, 0, view.getWidth(), view.getHeight(), 6 * unit);
                                } else {
                                    outline.setRoundRect(Math.round(r.left), Math.round(r.top),
                                            Math.round(r.right), Math.round(r.bottom), radius);
                                }
                                outline.setAlpha(0.5f);
                            }
                        });
                    }
                    if (type.equals("tilt")) tile.setCameraDistance(tile.getResources().getDisplayMetrics().density * 9000f);
                }
                default -> {
                }
            }
        }

        void captureTexts() {
            texts = new ArrayList<>();
            collect(tile, texts);
            textColors = new int[texts.size()];
            for (int i = 0; i < texts.size(); i++) textColors[i] = texts.get(i).getCurrentTextColor();
        }

        void apply(String type, float p) {
            switch (type) {
                case "lift" -> {
                    scale(1f + (spec.scale - 1f) * p);
                    tile.setTranslationZ(12f * unit * p);
                }
                case "glow" -> {
                    scale(1f + (spec.scale - 1f) * p);
                    if (decor != null) decor.setLevel(p);
                }
                case "outline", "underline" -> {
                    if (decor != null) decor.setLevel(p);
                }
                case "console" -> {
                    scale(1f + (spec.scale - 1f) * p);
                    tile.setTranslationY(-spec.lift * unit * p);
                    if (decor != null) decor.setLevel(p);
                }
                case "tilt" -> {
                    scale(1f + (spec.scale - 1f) * p);
                    tile.setRotationX(7f * p);
                    tile.setRotationY(-9f * p);
                    tile.setTranslationZ(14f * unit * p);
                }
                case "fill", "invert" -> {
                    if (invert != null) {
                        invert.accept(Math.max(0f, Math.min(1f, p)));
                        return;
                    }
                    if (sweep != null) sweep.set(p, type.equals("invert") ? ink : color);
                    int target = type.equals("invert") ? invertedInk() : fill != 0 ? fill | 0xFF000000 : ink;
                    for (int i = 0; texts != null && i < texts.size(); i++) {
                        texts.get(i).setTextColor(Colors.lerp(textColors[i], target, p));
                    }
                }
                default -> {
                }
            }
        }

        int invertedInk() {
            if ((fill >>> 24) > 0x40) return fill | 0xFF000000;
            int r = (ink >> 16) & 0xFF, g = (ink >> 8) & 0xFF, b = ink & 0xFF;
            return (0.299 * r + 0.587 * g + 0.114 * b) > 140 ? 0xFF0B0B0B : 0xFFFFFFFF;
        }

        void scale(float s) {
            // card.outline names a card the design paints elsewhere (Meridian's dash for the
            // forecast, moon and daylight cards, or Today's Conditions panel for wx). Growing the
            // tile would carry its ring off that static card by the scale's width, so a ring that
            // should hug the paint stays on it. card.focus is a region of this widget's own
            // drawing, so it grows with the paint as usual.
            if (tile instanceof CardSlot && ((CardSlot) tile).paintedElsewhere()) return;
            tile.setScaleX(s);
            tile.setScaleY(s);
        }

        void spotlight(boolean on) {
            ViewParent parent = tile.getParent();
            if (!(parent instanceof ViewGroup)) return;
            ViewGroup group = (ViewGroup) parent;
            if (on) {
                for (int i = 0; i < group.getChildCount(); i++) {
                    View child = group.getChildAt(i);
                    if (!child.isFocusable()) continue;
                    child.animate().alpha(child == tile ? 1f : 0.4f).setDuration(spec.durationMs).start();
                }
            } else {
                // Restore the row only once focus has really left it, not on a move between siblings.
                group.post(() -> {
                    if (group.hasFocus()) return;
                    for (int i = 0; i < group.getChildCount(); i++) {
                        View child = group.getChildAt(i);
                        if (child.isFocusable()) child.animate().alpha(1f).setDuration(spec.durationMs).start();
                    }
                });
            }
        }

        void release() {
            if (texts != null) {
                for (int i = 0; i < texts.size(); i++) texts.get(i).setTextColor(textColors[i]);
                texts = null;
            }
            if (follower != null) {
                tile.getViewTreeObserver().removeOnPreDrawListener(follower);
                follower = null;
            }
            if (decor != null) decor.stopSheen();
        }
    }

    static android.animation.TimeInterpolator sheenEasing(String name) {
        return switch (name == null ? "" : name) {
            case "linear" -> new android.view.animation.LinearInterpolator();
            case "ease-in" -> new android.view.animation.PathInterpolator(0.42f, 0f, 1f, 1f);
            case "ease-in-out" -> new android.view.animation.PathInterpolator(0.42f, 0f, 0.58f, 1f);
            case "cubic-out" -> t -> 1f - (1f - t) * (1f - t) * (1f - t);
            case "expo-out" -> t -> t >= 1f ? 1f : 1f - (float) Math.pow(2, -10 * t);
            default -> new android.view.animation.PathInterpolator(0f, 0f, 0.58f, 1f);
        };
    }

    /** {@link Invertible}, or public {@code setInvert(float)}/{@code getInvert()} methods, or null. */
    private static java.util.function.Consumer<Float> invertSetter(View tile) {
        if (tile instanceof Invertible) return ((Invertible) tile)::setInvert;
        try {
            java.lang.reflect.Method set = tile.getClass().getMethod("setInvert", float.class);
            tile.getClass().getMethod("getInvert");
            return amount -> {
                try {
                    set.invoke(tile, amount);
                } catch (ReflectiveOperationException ignored) {
                }
            };
        } catch (NoSuchMethodException | SecurityException e) {
            return null;
        }
    }

    /**
     * Focus scale and glow reach outside a tile. Let every ancestor up to the design surface draw
     * outside its bounds, except scrolling containers, whose off-screen rows must stay clipped.
     */
    /** The design surface (full screen, never clipped) hosts focus decor; fall back to the parent. */
    private static ViewGroup overlayHost(View tile) {
        ViewParent parent = tile.getParent();
        while (parent instanceof ViewGroup) {
            if (parent instanceof DesignSurface) return (ViewGroup) parent;
            parent = parent.getParent();
        }
        return tile.getParent() instanceof ViewGroup ? (ViewGroup) tile.getParent() : null;
    }

    /** The full transform from {@code tile}'s own coordinates into {@code host}'s (3-D poses included). */
    static void hostMatrix(View tile, ViewGroup host, android.graphics.Matrix out) {
        out.set(tile.getMatrix());
        out.postTranslate(tile.getLeft(), tile.getTop());
        ViewParent parent = tile.getParent();
        while (parent instanceof View && parent != host) {
            View view = (View) parent;
            out.postTranslate(-view.getScrollX(), -view.getScrollY());
            out.postConcat(view.getMatrix());
            out.postTranslate(view.getLeft(), view.getTop());
            parent = view.getParent();
        }
    }

    /** Maps a rect in {@code tile}'s own coordinates into {@code host}'s, through every transform. */
    private static void toHost(View tile, ViewGroup host, RectF rect) {
        tile.getMatrix().mapRect(rect);
        rect.offset(tile.getLeft(), tile.getTop());
        ViewParent parent = tile.getParent();
        while (parent instanceof View && parent != host) {
            View view = (View) parent;
            rect.offset(-view.getScrollX(), -view.getScrollY());
            view.getMatrix().mapRect(rect);
            rect.offset(view.getLeft(), view.getTop());
            parent = view.getParent();
        }
    }

    private static void unclipAncestors(View tile) {
        android.view.ViewParent parent = tile.getParent();
        while (parent instanceof ViewGroup && !(parent instanceof DesignSurface)) {
            ViewGroup group = (ViewGroup) parent;
            boolean scrolls = group instanceof androidx.recyclerview.widget.RecyclerView
                    || group instanceof android.widget.ScrollView
                    || group instanceof android.widget.HorizontalScrollView
                    || group instanceof android.widget.AbsListView;
            if (!scrolls) group.setClipChildren(false);
            parent = group.getParent();
        }
    }

    private static void collect(View view, List<TextView> out) {
        if (view instanceof TextView) {
            out.add((TextView) view);
        } else if (view instanceof ViewGroup) {
            ViewGroup g = (ViewGroup) view;
            for (int i = 0; i < g.getChildCount(); i++) collect(g.getChildAt(i), out);
        }
    }

    private static float radiusOf(Drawable background) {
        if (background instanceof GradientDrawable && Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            try {
                return ((GradientDrawable) background).getCornerRadius();
            } catch (RuntimeException ignored) {
            }
        }
        return 0f;
    }

    /** Glow, outline ring or underline bar in the parent's overlay, tracking the tile. */
    private final class Decor extends Drawable {
        final String type;
        final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        /** Glow only: the soft bloom behind the tile; {@link #paint} is the crisp ring. */
        final Paint bloom = new Paint(Paint.ANTI_ALIAS_FLAG);
        final RectF tileRect = new RectF();
        /** A tile with an exact outline ({@link FocusShape#focusOutline}): the outline in host space. */
        final android.graphics.Path local = new android.graphics.Path();
        final android.graphics.Path outline = new android.graphics.Path();
        final android.graphics.Matrix matrix = new android.graphics.Matrix();
        final float[] values = new float[9], lastValues = new float[9];
        boolean exact;
        float bloomRadius;
        /** Glow along an exact outline on API 31+: the outline stroked once and blurred on the GPU. */
        android.graphics.RenderNode bloomNode;
        boolean bloomDirty = true;
        /** {@code console}: the border ring (outline grown by gap + width, minus the gap) and a tight shadow. */
        final android.graphics.Path band = new android.graphics.Path();
        final Paint border = new Paint(Paint.ANTI_ALIAS_FLAG);
        final Paint sheenPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        final Paint shadowPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        android.graphics.RenderNode shadowNode;
        boolean shadowDirty = true;
        android.animation.Animator sheenAnimator;
        /** 0..1 eased position of the band across the tile; negative when no sweep is showing. */
        float sheenPhase = -1f;
        /** A unit-wide band (x 0..1) built once; each frame only moves it with a matrix. */
        android.graphics.LinearGradient sheenShader;
        final android.graphics.Matrix sheenMatrix = new android.graphics.Matrix();
        ViewGroup host;
        float level;
        float radius;

        Decor(String type) {
            this.type = type;
            paint.setColor(color);
            if (type.equals("glow")) {
                // Console-style selection: a crisp light ring just outside the shape, over a soft
                // bloom that is cut out around the tile so it never washes over the tile's art.
                paint.setStyle(Paint.Style.STROKE);
                paint.setStrokeWidth(Math.max(2f, 2.5f * unit));
                bloom.setStyle(Paint.Style.STROKE);
                bloom.setColor(color);
            } else if (type.equals("outline")) {
                paint.setStyle(Paint.Style.STROKE);
                paint.setStrokeWidth(Math.max(2f, 3f * unit));
            } else if (type.equals("console")) {
                border.setStyle(Paint.Style.FILL);
                border.setColor(borderColor);
                bloom.setStyle(Paint.Style.STROKE);
                bloom.setColor(color);
                shadowPaint.setStyle(Paint.Style.FILL);
                shadowPaint.setColor(0xFF000000);
            }
        }

        /**
         * Console: rebuilds the border ring from {@link #outline}. The stroked outline is turned
         * into a filled path and the tile (and the gap) is cut out with path boolean ops, so the
         * ring is one anti-aliased fill that hugs the slant at any scale, with no clip edges.
         */
        void buildConsole() {
            Paint stroker = new Paint(Paint.ANTI_ALIAS_FLAG);
            stroker.setStyle(Paint.Style.STROKE);
            stroker.setStrokeJoin(spec.borderRadius > 0 ? Paint.Join.ROUND : Paint.Join.MITER);
            stroker.setStrokeMiter(12f);
            android.graphics.Path base = outline;
            if (spec.borderRadius > 0) {
                base = new android.graphics.Path();
                Paint round = new Paint();
                round.setStyle(Paint.Style.FILL);
                round.setPathEffect(new android.graphics.CornerPathEffect(spec.borderRadius * unit));
                round.getFillPath(outline, base);
            }
            float gap = spec.borderGap * unit, width = Math.max(1f, spec.borderWidth * unit);
            stroker.setStrokeWidth(2f * (gap + width));
            band.rewind();
            stroker.getFillPath(base, band);
            band.op(outline, android.graphics.Path.Op.DIFFERENCE);
            if (gap > 0) {
                android.graphics.Path inner = new android.graphics.Path();
                stroker.setStrokeWidth(2f * gap);
                stroker.getFillPath(base, inner);
                inner.op(base, android.graphics.Path.Op.UNION);
                band.op(inner, android.graphics.Path.Op.DIFFERENCE);
            }
            float reach = Math.max(spec.shadowSize * unit * 2.2f, gap + width + 4f);
            float pad = Math.max(reach, Math.max(40f * unit, bloomRadius * 2.5f));
            setBounds(Math.round(tileRect.left - pad), Math.round(tileRect.top - pad),
                    Math.round(tileRect.right + pad), Math.round(tileRect.bottom + pad + spec.shadowSize * unit));
            bloomDirty = true;
            shadowDirty = true;
        }

        /**
         * Starts a sweep (after {@code sheenDelayMs}): {@code once} plays a single pass,
         * {@code loop} repeats every {@code sheenPeriodMs}. A TimeAnimator ticks on every vsync
         * and the band only moves by a shader matrix, so each frame is one GPU path fill with no
         * allocation. Its clock advances at most two frames per tick: a hitch (the first focus
         * after launch compiles GPU programs) delays the sweep instead of skipping it, so the
         * whole pass is always seen. Durations are real time; with system animations off there
         * is no sweep.
         */
        void playSheen() {
            stopSheen();
            if (!spec.sheen || spec.sheenIntensity <= 0 || !ValueAnimator.areAnimatorsEnabled()) return;
            final boolean loop = "loop".equals(spec.sheenRepeat);
            final float sweep = spec.sheenDurationMs;
            final float period = loop ? Math.max(sweep, spec.sheenPeriodMs) : sweep;
            final android.animation.TimeInterpolator ease = sheenEasing(spec.sheenEasing);
            final float[] clock = {-spec.sheenDelayMs};
            android.animation.TimeAnimator anim = new android.animation.TimeAnimator();
            anim.setTimeListener((animation, total, delta) -> {
                clock[0] += Math.min(delta, 34L);
                float at = clock[0];
                if (at < 0f) return;
                if (loop) at %= period;
                else if (at >= sweep) {
                    sheenPhase = -1f;
                    invalidateSelf();
                    animation.end();
                    return;
                }
                float t = at / sweep;
                float next = t < 1f ? ease.getInterpolation(t) : -1f;
                if (next != sheenPhase) {
                    sheenPhase = next;
                    invalidateSelf();
                }
            });
            sheenAnimator = anim;
            anim.start();
        }

        void stopSheen() {
            if (sheenAnimator != null) sheenAnimator.cancel();
            sheenAnimator = null;
            sheenPhase = -1f;
        }

        /**
         * The band's cross-section: a flat core then a smootherstep falloff on both sides,
         * sampled at many stops so even a faint band has no visible steps (the paint also dithers).
         */
        android.graphics.LinearGradient sheenShader() {
            if (sheenShader != null) return sheenShader;
            int n = 33;
            int[] colors = new int[n];
            float[] stops = new float[n];
            float core = (1f - spec.sheenSoftness) * 0.5f;
            for (int i = 0; i < n; i++) {
                float x = i / (n - 1f);
                float d = Math.abs(x - 0.5f);
                float a;
                if (d <= core * 0.5f) a = 1f;
                else {
                    float u = Math.min(1f, (d - core * 0.5f) / Math.max(1e-4f, 0.5f - core * 0.5f));
                    float v = 1f - u;
                    a = v * v * v * (v * (v * 6f - 15f) + 10f);
                }
                stops[i] = x;
                colors[i] = (Math.round(255 * a) << 24) | 0xFFFFFF;
            }
            sheenShader = new android.graphics.LinearGradient(0f, 0f, 1f, 0f, colors, stops,
                    android.graphics.Shader.TileMode.CLAMP);
            sheenPaint.setDither(true);
            sheenPaint.setShader(sheenShader);
            return sheenShader;
        }

        /** Called before every frame while focused; redraws only when the tile actually moved. */
        void follow(View tile) {
            if (host == null) return;
            local.rewind();
            if (tile instanceof FocusShape && ((FocusShape) tile).focusOutline(local)) {
                hostMatrix(tile, host, matrix);
                matrix.getValues(values);
                if (exact && java.util.Arrays.equals(values, lastValues)) return;
                System.arraycopy(values, 0, lastValues, 0, 9);
                exact = true;
                local.transform(matrix, outline);
                outline.computeBounds(tileRect, true);
                bloomDirty = true;
                paint.setStrokeJoin(Paint.Join.MITER);
                paint.setStrokeWidth(Math.max(3f, 5f * unit));
                bloom.setStrokeJoin(Paint.Join.MITER);
                float blur = Math.max(14f * unit, Math.min(52f * unit,
                        Math.min(tileRect.width(), tileRect.height()) * 0.12f));
                bloomRadius = blur * spec.glowSize;
                float pad = Math.max(40f * unit, bloomRadius * 2.5f);
                setBounds(Math.round(tileRect.left - pad), Math.round(tileRect.top - pad),
                        Math.round(tileRect.right + pad), Math.round(tileRect.bottom + pad));
                if (type.equals("console")) buildConsole();
                invalidateSelf();
                return;
            }
            exact = false;
            RectF next = new RectF(0, 0, tile.getWidth(), tile.getHeight());
            float shapeRadius = tile instanceof FocusShape ? ((FocusShape) tile).focusShape(next) : -1f;
            if (shapeRadius < 0) next.set(0, 0, tile.getWidth(), tile.getHeight());
            toHost(tile, host, next);
            if (next.equals(tileRect)) return;
            tileRect.set(next);
            Object tag = tile.getTag(R.id.design_focus_state);
            radius = (shapeRadius >= 0 ? shapeRadius : tag instanceof State ? ((State) tag).radius : 0f)
                    * tile.getScaleX();
            // The bloom scales with the tile, so small chips and large banners glow alike.
            float blur = Math.max(10f * unit, Math.min(44f * unit,
                    Math.min(tileRect.width(), tileRect.height()) * 0.22f));
            bloomRadius = blur * spec.glowSize;
            float pad = Math.max(40f * unit, bloomRadius * 2.5f);
            setBounds(Math.round(tileRect.left - pad), Math.round(tileRect.top - pad),
                    Math.round(tileRect.right + pad), Math.round(tileRect.bottom + pad));
            if (type.equals("console")) {
                // A plain tile's console outline is its rounded rect, so one drawing path serves all.
                outline.rewind();
                outline.addRoundRect(tileRect, radius, radius, android.graphics.Path.Direction.CW);
                buildConsole();
            }
            invalidateSelf();
        }

        void setLevel(float p) {
            level = Math.max(0f, Math.min(1f, p));
            // The sweep is not tied to the level: the first frame of a focus animation is level 0,
            // and stopping there would cancel the sweep that focus just started. release() stops it.
            invalidateSelf();
        }

        @Override
        public void draw(Canvas canvas) {
            if (level <= 0f) return;
            if (type.equals("console")) {
                drawConsole(canvas);
                return;
            }
            paint.setAlpha(Math.round((color >>> 24) * level));
            if (exact) {
                drawExact(canvas);
                return;
            }
            switch (type) {
                case "glow" -> {
                    // Bloom swells a beat after the ring (level^1.6). It is a Gaussian falloff of
                    // concentric rounded strokes outside the shape: identical on every GPU (mask
                    // filters are not reliable in hardware), and it never covers the tile's art.
                    int alpha = color >>> 24;
                    float swell = (float) Math.pow(level, 1.6);
                    int rings = 14;
                    float step = bloomRadius / rings;
                    bloom.setStrokeWidth(step + 0.75f);
                    for (int i = 0; i < rings; i++) {
                        float t = (i + 0.5f) / rings;
                        float d = 1.5f * unit + (i + 0.5f) * step;
                        bloom.setAlpha(Math.round(alpha * 0.46f * swell * (float) Math.exp(-t * t * 4.0)));
                        canvas.drawRoundRect(tileRect.left - d, tileRect.top - d, tileRect.right + d,
                                tileRect.bottom + d, radius + d, radius + d, bloom);
                    }
                    float gap = 3.5f * unit + paint.getStrokeWidth() / 2f;
                    paint.setAlpha(Math.round(alpha * Math.min(1f, level * 1.15f)));
                    canvas.drawRoundRect(tileRect.left - gap, tileRect.top - gap, tileRect.right + gap,
                            tileRect.bottom + gap, radius + gap, radius + gap, paint);
                }
                case "outline" -> {
                    // Just inside the tile's edge, so a tight container cannot cut the ring.
                    float inset = paint.getStrokeWidth() / 2f;
                    RectF ring = new RectF(tileRect.left + inset, tileRect.top + inset,
                            tileRect.right - inset, tileRect.bottom - inset);
                    canvas.drawRoundRect(ring, Math.max(0, radius - inset), Math.max(0, radius - inset), paint);
                }
                default -> {
                    // Underline: grows from the centre to the tile's width along its bottom edge.
                    float h = Math.max(2f, 4f * unit);
                    float half = tileRect.width() / 2f * level;
                    float cx = tileRect.centerX();
                    canvas.drawRect(cx - half, tileRect.bottom - h, cx + half, tileRect.bottom, paint);
                }
            }
        }

        /**
         * Glow and outline along an exact outline: a crisp ring on the edge and, for glow, a
         * Gaussian bloom of nested strokes kept outside the shape. Underline runs along the
         * outline's lowest edge.
         */
        private void drawExact(Canvas canvas) {
            int alpha = color >>> 24;
            switch (type) {
                case "glow" -> {
                    float swell = (float) Math.pow(level, 1.6);
                    canvas.save();
                    canvas.clipOutPath(outline);
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && canvas.isHardwareAccelerated()) {
                        drawBlurredBloom(canvas, alpha * spec.glowStrength * swell / 255f);
                        canvas.restore();
                        paint.setAlpha(Math.round(alpha * Math.min(1f, level * 1.15f)));
                        canvas.drawPath(outline, paint);
                        return;
                    }
                    // Nested strokes centred on the edge, widest first: each adds the falloff
                    // between its reach and the next one in, so the sum is a Gaussian profile.
                    int rings = 12;
                    for (int i = rings - 1; i >= 0; i--) {
                        float t = (i + 1f) / rings, inner = i / (float) rings;
                        float step = (float) (Math.exp(-inner * inner * 4.0) - Math.exp(-t * t * 4.0));
                        bloom.setStrokeWidth(2f * bloomRadius * t);
                        bloom.setAlpha(Math.round(alpha * spec.glowStrength * swell * step));
                        canvas.drawPath(outline, bloom);
                    }
                    canvas.restore();
                    paint.setAlpha(Math.round(alpha * Math.min(1f, level * 1.15f)));
                    canvas.drawPath(outline, paint);
                }
                case "outline" -> canvas.drawPath(outline, paint);
                default -> {
                    float h = Math.max(2f, 4f * unit);
                    float half = tileRect.width() / 2f * level;
                    float cx = tileRect.centerX();
                    canvas.drawRect(cx - half, tileRect.bottom - h, cx + half, tileRect.bottom, paint);
                }
            }
        }

        /**
         * Console focus (PS5/Xbox home style), back to front: a tight blurred drop shadow under the
         * lifted tile (cut out of the tile itself), an optional bloom, a slow soft light sweep
         * across the tile's own shape, then the crisp border ring.
         */
        private void drawConsole(Canvas canvas) {
            boolean gpu = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && canvas.isHardwareAccelerated();
            float s = spec.shadowSize * unit;
            if (gpu && s > 0 && spec.shadowOpacity > 0) {
                canvas.save();
                canvas.clipOutPath(outline);
                drawShadow(canvas, spec.shadowOpacity * level);
                canvas.restore();
            }
            if (gpu && spec.glowSize > 0 && spec.glowStrength > 0) {
                canvas.save();
                canvas.clipOutPath(outline);
                drawBlurredBloom(canvas, (color >>> 24) * spec.glowStrength * level / 255f);
                canvas.restore();
            }
            if (sheenPhase >= 0f && spec.sheen && spec.sheenIntensity > 0) {
                // Tilted soft band travelling left to right until it has fully left the tile.
                float w = tileRect.width(), h = tileRect.height();
                float bandW = Math.max(w * spec.sheenWidth, 24f * unit);
                double angle = Math.toRadians(spec.sheenAngle);
                float slant = (float) Math.abs(Math.tan(angle)) * h / 2f;
                float reach = bandW / (float) Math.cos(angle) / 2f + slant;
                float cx = tileRect.left - reach + (w + reach * 2f) * sheenPhase;
                android.graphics.LinearGradient shader = sheenShader();
                sheenMatrix.reset();
                sheenMatrix.setTranslate(-0.5f, 0f);
                sheenMatrix.postScale(bandW, 1f);
                sheenMatrix.postRotate(spec.sheenAngle);
                sheenMatrix.postTranslate(cx, tileRect.centerY());
                shader.setLocalMatrix(sheenMatrix);
                sheenPaint.setAlpha(Math.round(255 * spec.sheenIntensity * Math.min(1f, level * 1.6f)));
                canvas.drawPath(outline, sheenPaint);
            }
            border.setAlpha(Math.round((borderColor >>> 24) * Math.min(1f, level * 1.1f)));
            canvas.drawPath(band, border);
        }

        @android.annotation.TargetApi(Build.VERSION_CODES.S)
        private void drawShadow(Canvas canvas, float opacity) {
            if (shadowNode == null) shadowNode = new android.graphics.RenderNode("focus-shadow");
            if (shadowDirty) {
                shadowDirty = false;
                android.graphics.Rect b = getBounds();
                shadowNode.setPosition(b);
                android.graphics.RecordingCanvas rc = shadowNode.beginRecording(b.width(), b.height());
                float s = spec.shadowSize * unit;
                rc.translate(-b.left, -b.top + s * 0.45f);
                rc.drawPath(outline, shadowPaint);
                shadowNode.endRecording();
                shadowNode.setRenderEffect(android.graphics.RenderEffect.createBlurEffect(
                        s * 0.5f, s * 0.5f, android.graphics.Shader.TileMode.DECAL));
            }
            shadowNode.setAlpha(Math.max(0f, Math.min(1f, opacity)));
            canvas.drawRenderNode(shadowNode);
        }

        /**
         * A true Gaussian bloom: the outline stroked once into a render node that the GPU blurs at
         * full resolution, re-recorded only when the tile moved. Nested strokes band into visible
         * steps on a large card; this has no steps at any size.
         */
        @android.annotation.TargetApi(Build.VERSION_CODES.S)
        private void drawBlurredBloom(Canvas canvas, float opacity) {
            if (bloomNode == null) bloomNode = new android.graphics.RenderNode("focus-bloom");
            if (bloomDirty) {
                bloomDirty = false;
                android.graphics.Rect b = getBounds();
                bloomNode.setPosition(b);
                android.graphics.RecordingCanvas rc = bloomNode.beginRecording(b.width(), b.height());
                rc.translate(-b.left, -b.top);
                bloom.setAlpha(255);
                bloom.setStrokeWidth(bloomRadius * 0.9f);
                rc.drawPath(outline, bloom);
                bloomNode.endRecording();
                float sigma = bloomRadius * 0.5f;
                bloomNode.setRenderEffect(android.graphics.RenderEffect.createBlurEffect(
                        sigma, sigma, android.graphics.Shader.TileMode.DECAL));
            }
            bloomNode.setAlpha(Math.max(0f, Math.min(1f, opacity)));
            canvas.drawRenderNode(bloomNode);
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

    /** {@code fill}: an accent bar sweeping left to right behind the label; {@code invert}: a full fade. */
    private static final class Sweep extends Drawable {
        final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        final float radius;
        final RectF rect = new RectF();
        boolean full;
        float progress;
        int color;

        Sweep(float radius) {
            this.radius = radius;
        }

        void set(float p, int color) {
            progress = Math.max(0f, Math.min(1f, p));
            this.color = color;
            invalidateSelf();
        }

        @Override
        public void draw(Canvas canvas) {
            if (progress <= 0f) return;
            android.graphics.Rect b = getBounds();
            paint.setColor(color);
            if (full) {
                paint.setAlpha(Math.round((color >>> 24) * progress));
                rect.set(b);
            } else {
                rect.set(b.left, b.top, b.left + b.width() * progress, b.bottom);
            }
            canvas.drawRoundRect(rect, radius, radius, paint);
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
}
