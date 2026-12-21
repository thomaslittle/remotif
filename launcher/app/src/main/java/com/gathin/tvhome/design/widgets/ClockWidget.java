package com.gathin.tvhome.design.widgets;

import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.text.TextPaint;
import android.view.Gravity;
import android.view.View;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DesignWidget;
import com.gathin.tvhome.design.Style;

import java.text.DateFormatSymbols;
import java.time.LocalDate;
import java.time.LocalTime;
import java.time.format.DateTimeFormatter;
import java.util.Locale;

/** {@code clock}: digital, flip, analog, words and stacked faces. */
final class ClockWidget extends TickingWidget {
    static DesignWidget create(WidgetNode node, Style style, DesignContext ctx) {
        return new ClockWidget(style, ctx);
    }

    private final String face;
    private final boolean h24, seconds, showDate, meridiem;
    private final View view;
    private boolean shown;

    private ClockWidget(Style style, DesignContext ctx) {
        super(ctx, style);
        face = style.prop("face", "digital");
        h24 = ClockText.is24(style.prop("format", "24h"));
        seconds = style.prop("showSeconds", false);
        showDate = style.prop("showDate", false);
        meridiem = !h24 && style.prop("showMeridiem", true);
        Context c = ctx.android();
        view = switch (face) {
            case "flip" -> {
                FlipClockView flip = new FlipClockView(c, style, seconds, meridiem);
                String[] ampm = DateFormatSymbols.getInstance(Locale.getDefault()).getAmPmStrings();
                flip.setMeridiemLabels(ampm[0], ampm[1]);
                yield flip;
            }
            case "analog" -> new AnalogView(c, style, seconds);
            case "words" -> new WordsView(c, style);
            case "stacked" -> new DigitalView(c, style, true);
            default -> new DigitalView(c, style, false);
        };
        tick();
    }

    @Override
    public View view() {
        return view;
    }

    @Override
    protected Rate rate() {
        return seconds && !"words".equals(face) ? Rate.SECOND : Rate.MINUTE;
    }

    @Override
    protected void onStop() {
        if (view instanceof FlipClockView flip) flip.stopAnimations();
        if (view instanceof WordsView words) words.settle();
    }

    @Override
    protected void tick() {
        LocalTime now = LocalTime.now();
        String date = showDate
                ? style.font2.apply(DateTimeFormatter.ofPattern("EEEE d MMMM", Locale.getDefault()).format(LocalDate.now()))
                : null;
        String mer = meridiem ? ClockText.meridiem(now, Locale.getDefault()) : null;
        view.setContentDescription(ClockText.time(now, h24) + (mer == null ? "" : " " + mer));
        if (view instanceof FlipClockView flip) {
            String hh = ClockText.hours(now, h24);
            if (hh.length() == 1) hh = " " + hh;
            String text = hh + ClockText.minutes(now) + (seconds ? ClockText.seconds(now) : "");
            flip.setDate(date);
            flip.show(text, now.getHour() >= 12, shown && running());
        } else if (view instanceof AnalogView analog) {
            analog.set(now, date);
        } else if (view instanceof WordsView words) {
            words.set(WordClock.lit(now.getHour(), now.getMinute()), shown && running());
        } else if (view instanceof DigitalView digital) {
            digital.set(ClockText.hours(now, h24), ClockText.minutes(now),
                    seconds ? ClockText.seconds(now) : null,
                    mer == null ? null : style.font2.apply(mer), date);
        }
        shown = true;
    }

    // ---- digital / stacked -------------------------------------------------------------------

    /**
     * Digits in the primary font with tabular figures and a colon optically centered on the
     * figures. Seconds (muted, small, baseline aligned) and the meridiem (font2, cap aligned)
     * share a side column; the date sits beneath in font2.
     */
    static final class DigitalView extends View {
        private final Style style;
        private final boolean stacked;
        private String hh = "", mm = "", ss, mer, date;
        private boolean dirty = true;

        private final TextPaint big, small, merPaint, datePaint;
        private float capH, colonShift, colonW, sideGap, lineGap, dateGap;
        private float blockW, blockH;

        DigitalView(Context c, Style style, boolean stacked) {
            super(c);
            this.style = style;
            this.stacked = stacked;
            big = Ink.figures(style.font, style.font.sizePx, style.color);
            small = Ink.figures(style.font, style.font.sizePx, style.muted);
            merPaint = Ink.paint(style.font2, style.muted);
            datePaint = Ink.paint(style.font2, style.muted);
        }

        void set(String hh, String mm, String ss, String mer, String date) {
            boolean widthChanged = hh.length() != this.hh.length() || !eq(mer, this.mer) || !eq(date, this.date)
                    || (ss == null) != (this.ss == null);
            this.hh = hh;
            this.mm = mm;
            this.ss = ss;
            this.mer = mer;
            this.date = date;
            if (widthChanged) dirty = true;
            invalidate();
        }

        private static boolean eq(String a, String b) {
            return a == null ? b == null : a.equals(b);
        }

        @Override
        protected void onSizeChanged(int w, int h, int oldw, int oldh) {
            dirty = true;
        }

        private void measure(float size) {
            big.setTextSize(size);
            capH = Ink.figureHeight(big);
            colonShift = -capH / 2f - Ink.glyphCenter(big, ":");
            colonW = big.measureText(":");
            small.setTextSize(size * 0.36f);
            merPaint.setTextSize(Math.max(style.font2.sizePx, size * 0.2f));
            datePaint.setTextSize(Math.max(style.font2.sizePx, size * 0.13f));
            sideGap = size * 0.09f;
            lineGap = capH * 0.2f;
            dateGap = capH * 0.24f;
            float side = 0;
            if (ss != null) side = Math.max(side, big.measureText("00") * 0.36f);
            if (mer != null) side = Math.max(side, Ink.width(merPaint, mer));
            float sideW = side > 0 ? sideGap + side : 0;
            float wh = big.measureText(hh), wm = big.measureText(mm);
            if (stacked) {
                blockW = Math.max(wh, wm + sideW);
                blockH = capH * 2 + lineGap;
            } else {
                blockW = wh + colonW + wm + sideW;
                blockH = capH;
            }
            if (date != null) {
                blockW = Math.max(blockW, Ink.width(datePaint, date));
                blockH += dateGap + Ink.capHeight(datePaint) + datePaint.getFontMetrics().descent;
            }
        }

        private void layoutText() {
            dirty = false;
            float size = style.font.sizePx;
            measure(size);
            float k = Math.min(1f, Math.min(getWidth() / Math.max(1f, blockW), getHeight() / Math.max(1f, blockH)));
            if (k < 1f) measure(size * k * 0.98f);
        }

        @Override
        protected void onDraw(Canvas canvas) {
            if (getWidth() <= 0) return;
            if (dirty) layoutText();
            int valign = style.valign == Gravity.TOP && getHeight() < 2 * big.getTextSize()
                    ? Gravity.CENTER_VERTICAL : style.valign;
            float top = Ink.alignY(valign, 0, getHeight(), blockH);
            float left = Ink.alignX(style.align, 0, getWidth(), blockW);
            float baseline = top + capH;
            float sideX;
            if (stacked) {
                float wh = big.measureText(hh), wm = big.measureText(mm);
                float sideW = blockW - Math.max(wh, wm);
                canvas.drawText(hh, Ink.alignX(style.align, left, left + blockW, wh), baseline, big);
                baseline += capH + lineGap;
                float mx = Ink.alignX(style.align, left, left + blockW, wm + Math.max(0, sideW));
                canvas.drawText(mm, mx, baseline, big);
                sideX = mx + wm + sideGap;
            } else {
                float x = left;
                canvas.drawText(hh, x, baseline, big);
                x += big.measureText(hh);
                canvas.drawText(":", x, baseline + colonShift, big);
                x += colonW;
                canvas.drawText(mm, x, baseline, big);
                sideX = x + big.measureText(mm) + sideGap;
            }
            if (mer != null) canvas.drawText(mer, sideX, baseline - capH + Ink.capHeight(merPaint), merPaint);
            if (ss != null) canvas.drawText(ss, sideX, baseline, small);
            if (date != null) {
                float w = Ink.width(datePaint, date);
                float dy = baseline + dateGap + Ink.capHeight(datePaint);
                canvas.drawText(date, Ink.alignX(style.align, left, left + blockW, w), dy, datePaint);
            }
        }
    }

    // ---- analog ------------------------------------------------------------------------------

    /** Drawn face: 60 minute ticks, heavier hour ticks, hands in color, seconds in accent. */
    static final class AnalogView extends View {
        private final Style style;
        private final boolean seconds;
        private LocalTime time = LocalTime.now();
        private String date;
        private final Paint minorTick, majorTick, hourHand, minuteHand, secondHand, hub, secondHub;
        private final TextPaint datePaint;

        AnalogView(Context c, Style style, boolean seconds) {
            super(c);
            this.style = style;
            this.seconds = seconds;
            minorTick = Ink.stroke(style.muted, 1);
            majorTick = Ink.stroke(style.color, 1);
            hourHand = Ink.stroke(style.color, 1);
            minuteHand = Ink.stroke(style.color, 1);
            secondHand = Ink.stroke(style.accent, 1);
            hub = Ink.fill(style.color);
            secondHub = Ink.fill(style.accent);
            datePaint = Ink.paint(style.font2, style.muted);
            datePaint.setTextAlign(Paint.Align.CENTER);
        }

        void set(LocalTime t, String date) {
            time = t;
            this.date = date;
            invalidate();
        }

        @Override
        protected void onDraw(Canvas canvas) {
            float d = Math.min(getWidth(), getHeight());
            if (d <= 0) return;
            float r = d / 2f;
            float cx = Ink.alignX(style.align, 0, getWidth(), d) + r;
            float cy = Ink.alignY(style.valign == Gravity.TOP ? Gravity.CENTER_VERTICAL : style.valign,
                    0, getHeight(), d) + r;
            r *= 0.97f;
            minorTick.setStrokeWidth(Math.max(1f, r * 0.008f));
            majorTick.setStrokeWidth(Math.max(2f, r * 0.022f));
            for (int i = 0; i < 60; i++) {
                boolean major = i % 5 == 0;
                double a = Math.toRadians(i * 6);
                float outer = r, inner = r * (major ? (i % 15 == 0 ? 0.84f : 0.88f) : 0.95f);
                float sx = (float) Math.sin(a), sy = (float) -Math.cos(a);
                canvas.drawLine(cx + sx * inner, cy + sy * inner, cx + sx * outer, cy + sy * outer,
                        major ? majorTick : minorTick);
            }
            if (date != null) {
                datePaint.setTextSize(Math.max(style.font2.sizePx * 0.8f, r * 0.09f));
                canvas.drawText(date, cx, cy + r * 0.42f, datePaint);
            }
            float sec = time.getSecond();
            float minute = time.getMinute() + sec / 60f;
            float hour = (time.getHour() % 12) + minute / 60f;
            hourHand.setStrokeWidth(Math.max(3f, r * 0.055f));
            minuteHand.setStrokeWidth(Math.max(2f, r * 0.034f));
            secondHand.setStrokeWidth(Math.max(1.5f, r * 0.012f));
            hand(canvas, cx, cy, hour * 30f, r * 0.52f, r * 0.08f, hourHand);
            hand(canvas, cx, cy, minute * 6f, r * 0.8f, r * 0.08f, minuteHand);
            canvas.drawCircle(cx, cy, r * 0.045f, hub);
            if (seconds) {
                hand(canvas, cx, cy, time.getSecond() * 6f, r * 0.88f, r * 0.18f, secondHand);
                canvas.drawCircle(cx, cy, r * 0.028f, secondHub);
            }
        }

        private static void hand(Canvas c, float cx, float cy, float deg, float len, float tail, Paint p) {
            double a = Math.toRadians(deg);
            float sx = (float) Math.sin(a), sy = (float) -Math.cos(a);
            c.drawLine(cx - sx * tail, cy - sy * tail, cx + sx * len, cy + sy * len, p);
        }
    }

    // ---- words -------------------------------------------------------------------------------

    /**
     * The whole word grid flows through the rect in the primary font at the largest size (up to
     * the design size) that fits. Lines are justified like a fixed letter grid; lit words take
     * {@code color}, the rest {@code muted}, and changes cross-fade.
     */
    static final class WordsView extends View {
        private final Style style;
        private final String[] words = new String[WordClock.WORDS.length];
        private final float[] glow = new float[words.length];
        private final float[] from = new float[words.length];
        private boolean[] lit = new boolean[words.length];
        private final TextPaint paint;
        private float[] xs = new float[words.length];
        private int[] lineOf = new int[words.length];
        private float lineH, capH, blockH;
        private int lines;
        private boolean dirty = true;
        private ValueAnimator fade;

        WordsView(Context c, Style style) {
            super(c);
            this.style = style;
            for (int i = 0; i < words.length; i++) {
                words[i] = "lower".equals(style.font.textCase)
                        ? WordClock.WORDS[i].toLowerCase(Locale.getDefault()) : WordClock.WORDS[i];
            }
            paint = Ink.paint(style.font, style.color);
        }

        void set(boolean[] next, boolean animate) {
            boolean same = true;
            for (int i = 0; i < next.length; i++) same &= next[i] == lit[i];
            if (same && fade == null) {
                for (int i = 0; i < glow.length; i++) glow[i] = next[i] ? 1 : 0;
                invalidate();
                return;
            }
            if (same) return;
            lit = next.clone();
            if (fade != null) fade.cancel();
            if (!animate || !isAttachedToWindow()) {
                for (int i = 0; i < glow.length; i++) glow[i] = lit[i] ? 1 : 0;
                fade = null;
                setContentDescription(phrase());
                invalidate();
                return;
            }
            System.arraycopy(glow, 0, from, 0, glow.length);
            fade = ValueAnimator.ofFloat(0f, 1f);
            fade.setDuration(900);
            fade.addUpdateListener(a -> {
                float t = (float) a.getAnimatedValue();
                for (int i = 0; i < glow.length; i++) {
                    float target = lit[i] ? 1 : 0;
                    glow[i] = from[i] + (target - from[i]) * t;
                }
                invalidate();
            });
            fade.start();
            setContentDescription(phrase());
        }

        void settle() {
            if (fade != null) fade.end();
            fade = null;
        }

        private String phrase() {
            StringBuilder b = new StringBuilder();
            for (int i = 0; i < words.length; i++) if (lit[i]) b.append(b.length() > 0 ? " " : "").append(words[i]);
            return b.toString();
        }

        @Override
        protected void onSizeChanged(int w, int h, int oldw, int oldh) {
            dirty = true;
        }

        /** Greedy flow at {@code size}; returns the number of lines, or -1 if a word is too wide. */
        private int flow(float size, float width) {
            paint.setTextSize(size);
            float space = paint.measureText(" ");
            float x = 0;
            int line = 0;
            for (int i = 0; i < words.length; i++) {
                float w = Ink.width(paint, words[i]);
                if (w > width) return -1;
                if (x > 0 && x + space + w > width) {
                    line++;
                    x = 0;
                }
                if (x > 0) x += space;
                xs[i] = x;
                lineOf[i] = line;
                x += w;
            }
            return line + 1;
        }

        private void layoutWords() {
            dirty = false;
            float W = getWidth(), H = getHeight();
            if (W <= 0 || H <= 0) return;
            float lh = style.font.lineHeight > 0 ? style.font.lineHeight : 1.0f;
            float lo = 8f, hi = style.font.sizePx, best = lo;
            for (int iter = 0; iter < 18; iter++) {
                float mid = (lo + hi) / 2f;
                int n = flow(mid, W);
                paint.setTextSize(mid);
                float height = n < 0 ? Float.MAX_VALUE : Ink.capHeight(paint) + (n - 1) * mid * lh;
                if (n > 0 && height <= H) {
                    best = mid;
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            lines = flow(best, W);
            lineH = best * lh;
            capH = Ink.capHeight(paint);
            blockH = capH + (lines - 1) * lineH;
            justify(W);
        }

        /** Spreads each full line across the width (unless the gaps would gape); the last aligns. */
        private void justify(float W) {
            float space = paint.measureText(" ");
            for (int line = 0; line < lines; line++) {
                int first = -1, last = -1;
                for (int i = 0; i < words.length; i++) {
                    if (lineOf[i] != line) continue;
                    if (first < 0) first = i;
                    last = i;
                }
                if (first < 0) continue;
                float end = xs[last] + Ink.width(paint, words[last]);
                int gaps = last - first;
                float extra = W - end;
                if (line < lines - 1 && gaps > 0 && extra / gaps < space * 2.6f) {
                    for (int i = first; i <= last; i++) xs[i] += extra * (i - first) / gaps;
                } else {
                    float shift = Ink.alignX(style.align, 0, W, end);
                    for (int i = first; i <= last; i++) xs[i] += shift;
                }
            }
        }

        @Override
        protected void onDraw(Canvas canvas) {
            if (dirty) layoutWords();
            if (lines <= 0) return;
            float top = Ink.alignY(style.valign, 0, getHeight(), blockH);
            for (int i = 0; i < words.length; i++) {
                paint.setColor(Colors.mix(style.muted, style.color, glow[i]));
                canvas.drawText(words[i], xs[i], top + capH + lineOf[i] * lineH, paint);
            }
        }
    }
}
