package com.gathin.tvhome.design.widgets;

import android.content.Context;
import android.graphics.BlurMaskFilter;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Shader;
import android.provider.Settings;
import android.view.View;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DesignWidget;
import com.gathin.tvhome.design.Style;
import com.gathin.tvhome.design.audio.AudioSpectrum;
import com.gathin.tvhome.design.audio.AudioSpectrumMath;

import java.util.List;
import java.util.Locale;

/**
 * {@code spectrum}: a restrained audio spectrum driven only by the TV's output-mix Visualizer.
 * It defaults off; without the explicit RECORD_AUDIO grant it shows the consent state rather
 * than inventing motion. The data source is shared by every audio widget.
 */
final class SpectrumWidget implements DesignWidget {
    static DesignWidget create(WidgetNode node, Style style, DesignContext ctx) {
        return new SpectrumWidget(style, ctx);
    }

    private final Style style;
    private final DesignContext ctx;
    private final SpectrumView view;
    private final boolean enabled;
    private final int bands;
    private final float sensitivity;
    private final float smoothing;
    private final float glow;
    private final String kind;
    private final boolean showState;
    private final boolean reduced;
    private AudioSpectrum.Handle audio;
    private boolean running;

    private SpectrumWidget(Style style, DesignContext ctx) {
        this.style = style;
        this.ctx = ctx;
        enabled = style.prop("enabled", false);
        bands = Math.max(4, Math.min(32, style.prop("bands", 16)));
        sensitivity = (float) Math.max(0.25, Math.min(4, style.prop("sensitivity", 1.0)));
        smoothing = (float) Math.max(0, Math.min(0.95, style.prop("smoothing", 0.65)));
        glow = (float) Math.max(0, Math.min(1, style.prop("glow", 0.2)));
        showState = style.prop("showState", true);
        String look = style.prop("style", "bars");
        kind = look.equals("mirror") || look.equals("radial") ? look : "bars";
        reduced = reducedMotion(ctx.android());
        List<Integer> colors = style.propColors("colors");
        if (colors.isEmpty()) colors = List.of(style.accent);
        view = new SpectrumView(ctx.android(), ctx, style, bands, kind, colors, glow, smoothing,
                showState, reduced || !style.prop("animate", true));
    }

    private static boolean reducedMotion(Context context) {
        try {
            if (Settings.Global.getFloat(context.getContentResolver(),
                    Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f) return true;
            return "reduce".equals(Settings.Global.getString(context.getContentResolver(),
                    "remotif_shader_motion"));
        } catch (RuntimeException ignored) {
            return false;
        }
    }

    @Override public View view() {
        return view;
    }

    @Override public void start() {
        if (running) return;
        running = true;
        if (enabled) audio = AudioSpectrum.acquire(ctx.android());
        final int rate = reduced ? 10 : 30;
        ctx.onFrame(rate, () -> {
            if (!running) return;
            if (enabled) {
                AudioSpectrum.recheck();
                AudioSpectrum.Snapshot snapshot = AudioSpectrum.snapshot();
                view.set(snapshot, sensitivity);
            } else {
                view.set(null, sensitivity);
            }
            view.invalidate();
        });
        view.invalidate();
    }

    @Override public void stop() {
        if (!running) return;
        running = false;
        if (audio != null) {
            audio.close();
            audio = null;
        }
    }

    static final class SpectrumView extends View {
        private final Style style;
        private final int bars;
        private final String kind;
        private final int[] colors;
        private final float glow;
        private final boolean showState;
        private final boolean animate;
        private final DesignContext ctx;
        private final float smoothing;
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint glowPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final RectF rect = new RectF();
        private final Path path = new Path();
        private float[] current, target;
        private float level;
        private AudioSpectrumMath.State state = AudioSpectrumMath.State.OFF;
        private long lastNanos;

        SpectrumView(Context context, DesignContext ctx, Style style, int bars, String kind,
                     List<Integer> colors, float glow, float smoothing, boolean showState,
                     boolean animate) {
            super(context);
            this.ctx = ctx;
            this.style = style;
            this.bars = bars;
            this.kind = kind;
            this.glow = glow;
            this.smoothing = smoothing;
            this.showState = showState;
            this.animate = animate;
            this.colors = new int[colors.size()];
            for (int i = 0; i < colors.size(); i++) this.colors[i] = colors.get(i);
            current = new float[bars];
            target = new float[bars];
            glowPaint.setMaskFilter(new BlurMaskFilter(Math.max(1, ctx.px(8)),
                    BlurMaskFilter.Blur.NORMAL));
            setWillNotDraw(false);
        }

        void set(AudioSpectrum.Snapshot snapshot, float sensitivity) {
            if (snapshot == null) {
                state = AudioSpectrumMath.State.OFF;
                target = new float[bars];
                level = 0;
                return;
            }
            state = snapshot.state;
            float[] source = AudioSpectrumMath.amplify(
                    AudioSpectrumMath.resample(snapshot.bands, bars), sensitivity);
            target = source;
            level = Math.min(1f, snapshot.level * sensitivity);
            setContentDescription("Audio spectrum · " + AudioSpectrumMath.label(state));
        }

        @Override protected void onDraw(Canvas canvas) {
            int w = getWidth(), h = getHeight();
            if (w <= 0 || h <= 0) return;
            paint.setStyle(Paint.Style.FILL);
            paint.setMaskFilter(null);
            drawState(canvas, w, h);
            if (state == AudioSpectrumMath.State.OFF || state == AudioSpectrumMath.State.PERMISSION
                    || state == AudioSpectrumMath.State.UNAVAILABLE) return;
            float[] values = step();
            if (kind.equals("radial")) drawRadial(canvas, w, h, values);
            else drawBars(canvas, w, h, values);
        }

        private float[] step() {
            long now = System.nanoTime();
            float dt = lastNanos == 0 ? 0.016f : (now - lastNanos) / 1e9f;
            lastNanos = now;
            if (!animate) {
                current = target.clone();
            } else {
                current = AudioSpectrumMath.smooth(current, target, smoothing, Math.min(0.1f, dt));
            }
            return current;
        }

        private void drawBars(Canvas canvas, int w, int h, float[] values) {
            float gap = Math.max(1f, w * 0.008f);
            float bar = Math.max(1f, (w - gap * (values.length - 1)) / values.length);
            float base = kind.equals("mirror") ? h * 0.5f : h - 1;
            float max = kind.equals("mirror") ? h * 0.44f : h * 0.76f;
            paint.setShader(gradient(w, h));
            if (glow > 0 && animate) {
                glowPaint.setShader(gradient(w, h));
                glowPaint.setAlpha(Math.round(70 * glow));
            }
            rect.set(0, 0, 0, 0);
            for (int i = 0; i < values.length; i++) {
                float x = i * (bar + gap);
                float height = Math.max(2, values[i] * max);
                rect.set(x, base - height, x + bar, base);
                if (glow > 0 && animate) {
                    canvas.drawRoundRect(rect, bar * 0.35f, bar * 0.35f, glowPaint);
                    rect.set(x, base, x + bar, base + height);
                    canvas.drawRoundRect(rect, bar * 0.35f, bar * 0.35f, glowPaint);
                }
                canvas.drawRoundRect(rect, bar * 0.35f, bar * 0.35f, paint);
                if (kind.equals("mirror")) {
                    rect.set(x, base, x + bar, base + height);
                    canvas.drawRoundRect(rect, bar * 0.35f, bar * 0.35f, paint);
                }
            }
            paint.setShader(null);
            glowPaint.setShader(null);
        }

        private void drawRadial(Canvas canvas, int w, int h, float[] values) {
            float cx = w / 2f, cy = h / 2f;
            float inner = Math.min(w, h) * 0.18f;
            float max = Math.min(w, h) * 0.34f;
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeCap(Paint.Cap.ROUND);
            paint.setStrokeWidth(Math.max(2, Math.min(w, h) * 0.035f));
            paint.setColor(colors[0]);
            if (glow > 0 && animate) glowPaint.setColor(colors[0]);
            for (int i = 0; i < values.length; i++) {
                double angle = -Math.PI / 2 + i * Math.PI * 2 / values.length;
                float length = inner + values[i] * max;
                float x1 = cx + (float) Math.cos(angle) * inner;
                float y1 = cy + (float) Math.sin(angle) * inner;
                float x2 = cx + (float) Math.cos(angle) * length;
                float y2 = cy + (float) Math.sin(angle) * length;
                if (glow > 0 && animate) canvas.drawLine(x1, y1, x2, y2, glowPaint);
                canvas.drawLine(x1, y1, x2, y2, paint);
            }
            paint.setStyle(Paint.Style.FILL);
        }

        private Shader gradient(int w, int h) {
            if (colors.length == 1) return new LinearGradient(0, h, 0, 0, colors[0], colors[0],
                    Shader.TileMode.CLAMP);
            return new LinearGradient(0, h, 0, 0, colors, null, Shader.TileMode.CLAMP);
        }

        private void drawState(Canvas canvas, int w, int h) {
            if (!showState || state == AudioSpectrumMath.State.LIVE) return;
            if (state == AudioSpectrumMath.State.QUIET || state == AudioSpectrumMath.State.STARTING) {
                text(canvas, AudioSpectrumMath.label(state), style.font2, style.muted,
                        Math.min(style.font2.sizePx, h * 0.16f), 0, h * 0.18f, Paint.Align.LEFT);
                return;
            }
            String title = switch (state) {
                case OFF -> "AUDIO REACTION OFF";
                case PERMISSION -> "AUDIO PERMISSION NEEDED";
                case UNAVAILABLE -> "AUDIO UNAVAILABLE";
                default -> "";
            };
            String detail = state == AudioSpectrumMath.State.OFF
                    ? "Enable in Remotif settings"
                    : state == AudioSpectrumMath.State.PERMISSION
                    ? "Enable output audio in Remotif settings"
                    : "Output mix unavailable";
            float size = Math.max(11, Math.min(style.font.sizePx, h * 0.18f));
            text(canvas, title, style.font, style.color, size, 0, h * 0.42f, Paint.Align.LEFT);
            text(canvas, detail, style.font2, style.muted,
                    Math.max(9, Math.min(style.font2.sizePx, h * 0.13f)), 0, h * 0.42f + size * 1.1f,
                    Paint.Align.LEFT);
        }

        private void text(Canvas canvas, String value, DesignContext.Font font, int color, float size,
                          float x, float y, Paint.Align align) {
            paint.setTypeface(font.typeface);
            paint.setTextSize(size);
            paint.setLetterSpacing(font.tracking);
            paint.setColor(color);
            paint.setTextAlign(align);
            paint.setStyle(Paint.Style.FILL);
            canvas.drawText(font.apply(value == null ? "" : value), x, y, paint);
        }
    }
}
