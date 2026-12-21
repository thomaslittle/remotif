package com.gathin.tvhome.design.widgets;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.text.TextPaint;
import android.view.Gravity;
import android.view.View;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DesignWidget;
import com.gathin.tvhome.design.Style;

import java.time.LocalDate;
import java.time.ZonedDateTime;
import java.util.Locale;

/**
 * {@code progress}: how far through the day/week/month/year we are, as a ring, a bar, a row of
 * dots or a bare percentage. Fill in accent over a muted track; label and percent in font.
 */
final class ProgressWidget extends TickingWidget {
    static DesignWidget create(WidgetNode node, Style style, DesignContext ctx) {
        return new ProgressWidget(style, ctx);
    }

    private final String kind;
    private final String label;
    private final ProgressView view;

    private ProgressWidget(Style style, DesignContext ctx) {
        super(ctx, style);
        kind = style.prop("kind", "day");
        label = style.prop("label", "");
        view = new ProgressView(ctx.android(), style, style.prop("style", "bar"));
        tick();
    }

    @Override
    public View view() {
        return view;
    }

    @Override
    protected Rate rate() {
        return Rate.MINUTE;
    }

    @Override
    protected void tick() {
        ZonedDateTime now = ZonedDateTime.now();
        DesignContext.Place place = style.place();
        String text = Placeholders.apply(label, LocalDate.now(), place == null ? null : place.name, Locale.getDefault());
        double f = PeriodProgress.fraction(kind, now);
        view.set(style.font.apply(text), f, PeriodProgress.dots(kind, now));
    }

    static final class ProgressView extends View {
        private final Style style;
        private final String look;
        private String label = "";
        private double fraction;
        private int dots;
        private final TextPaint labelPaint, pctPaint;
        private final Paint track, fill, trackStroke, fillStroke;
        private final RectF r = new RectF();

        ProgressView(Context c, Style style, String look) {
            super(c);
            this.style = style;
            this.look = look;
            labelPaint = Ink.paint(style.font, style.color);
            pctPaint = Ink.figures(style.font, style.font.sizePx, style.color);
            int trackColor = Colors.alpha(style.muted) > 0x80 ? Colors.fade(style.muted, 0.45f) : style.muted;
            track = Ink.fill(trackColor);
            fill = Ink.fill(style.accent);
            trackStroke = Ink.stroke(trackColor, 1);
            fillStroke = Ink.stroke(style.accent, 1);
        }

        void set(String label, double fraction, int dots) {
            this.label = label == null ? "" : label;
            this.fraction = fraction;
            this.dots = dots;
            setContentDescription((this.label.isEmpty() ? "" : this.label + " ")
                    + PeriodProgress.percent(fraction) + "%");
            invalidate();
        }

        private String pct() {
            return PeriodProgress.percent(fraction) + "%";
        }

        @Override
        protected void onDraw(Canvas canvas) {
            float W = getWidth(), H = getHeight();
            if (W <= 0 || H <= 0) return;
            labelPaint.setTextSize(style.font.sizePx);
            pctPaint.setTextSize(style.font.sizePx);
            switch (look) {
                case "ring" -> ring(canvas, W, H);
                case "dots" -> dots(canvas, W, H);
                case "percent" -> percent(canvas, W, H);
                default -> bar(canvas, W, H);
            }
        }

        /** Label and percent on one line, a slim rounded bar beneath. */
        private void bar(Canvas canvas, float W, float H) {
            float cap = Ink.capHeight(labelPaint);
            float thick = Math.max(2f, Math.min(H * 0.14f, cap * 0.5f));
            float gap = Math.max(cap * 0.7f, (H - cap - thick) * 0.5f);
            float block = cap + gap + thick;
            if (block > H) {
                float k = H / block;
                labelPaint.setTextSize(labelPaint.getTextSize() * k);
                pctPaint.setTextSize(labelPaint.getTextSize());
                cap = Ink.capHeight(labelPaint);
                gap *= k;
                thick = Math.max(2f, thick * k);
                block = cap + gap + thick;
            }
            float top = Ink.alignY(style.valign == Gravity.TOP ? Gravity.CENTER_VERTICAL : style.valign, 0, H, block);
            String p = pct();
            float pw = Ink.width(pctPaint, p);
            String l = Ink.fitLine(labelPaint, label, W - pw - cap * 1.5f, 0.8f);
            canvas.drawText(l, 0, top + cap, labelPaint);
            canvas.drawText(p, W - pw, top + cap, pctPaint);
            float y = top + cap + gap;
            r.set(0, y, W, y + thick);
            canvas.drawRoundRect(r, thick / 2f, thick / 2f, track);
            float x = (float) (W * fraction);
            if (x > 0.5f) {
                r.set(0, y, Math.max(thick, x), y + thick);
                canvas.drawRoundRect(r, thick / 2f, thick / 2f, fill);
            }
        }

        /** [label]  ● ● ● ◐ ○ ○  [percent] — completed units filled, the current one partly. */
        private void dots(Canvas canvas, float W, float H) {
            float cap = Ink.capHeight(labelPaint);
            if (cap > H * 0.8f) {
                labelPaint.setTextSize(labelPaint.getTextSize() * H * 0.8f / cap);
                pctPaint.setTextSize(labelPaint.getTextSize());
                cap = Ink.capHeight(labelPaint);
            }
            float cy = H / 2f, base = cy + cap / 2f;
            float pad = cap * 1.6f;
            float lw = label.isEmpty() ? 0 : Ink.width(labelPaint, label);
            String p = pct();
            float pw = Ink.width(pctPaint, p);
            float left = lw > 0 ? lw + pad : 0, right = W - pw - pad;
            if (lw > 0) canvas.drawText(label, 0, base, labelPaint);
            canvas.drawText(p, W - pw, base, pctPaint);
            int n = Math.max(1, dots);
            float span = right - left;
            if (span <= 0) return;
            float pitch = span / n;
            float radius = Math.min(pitch * 0.32f, Math.max(cap * 0.5f, H * 0.18f));
            double units = fraction * n;
            int whole = (int) Math.floor(units);
            float part = (float) (units - whole);
            trackStroke.setStrokeWidth(Math.max(1f, radius * 0.22f));
            for (int i = 0; i < n; i++) {
                float cx = left + pitch * (i + 0.5f);
                if (i < whole) {
                    canvas.drawCircle(cx, cy, radius, fill);
                } else {
                    canvas.drawCircle(cx, cy, radius, track);
                    if (i == whole && part > 0.02f) {
                        r.set(cx - radius, cy - radius, cx + radius, cy + radius);
                        canvas.drawArc(r, -90, 360 * part, true, fill);
                    }
                }
            }
        }

        /** A ring with the percent inside and the label beside it (or below when tall). */
        private void ring(Canvas canvas, float W, float H) {
            float d = Math.min(W, H);
            float stroke = Math.max(2f, d * 0.09f);
            float cap = Ink.capHeight(pctPaint);
            float maxCap = d * 0.2f;
            if (cap > maxCap) {
                pctPaint.setTextSize(pctPaint.getTextSize() * maxCap / cap);
                cap = maxCap;
            }
            boolean beside = !label.isEmpty() && W - d > d * 0.6f;
            float labelW = beside ? Ink.width(labelPaint, label) + d * 0.25f : 0;
            float blockW = beside ? Math.min(W, d + labelW) : d;
            float x0 = Ink.alignX(style.align, 0, W, blockW);
            float cx = x0 + d / 2f, cy = Ink.alignY(style.valign == Gravity.TOP ? Gravity.CENTER_VERTICAL : style.valign, 0, H, d) + d / 2f;
            float rad = d / 2f - stroke / 2f;
            r.set(cx - rad, cy - rad, cx + rad, cy + rad);
            trackStroke.setStrokeWidth(stroke);
            fillStroke.setStrokeWidth(stroke);
            canvas.drawOval(r, trackStroke);
            if (fraction > 0.002) canvas.drawArc(r, -90, (float) (360 * fraction), false, fillStroke);
            String p = pct();
            canvas.drawText(p, cx - Ink.width(pctPaint, p) / 2f, cy + cap / 2f, pctPaint);
            if (beside) {
                String l = Ink.fitLine(labelPaint, label, W - (x0 + d + d * 0.25f), 0.8f);
                canvas.drawText(l, x0 + d + d * 0.25f, cy + Ink.capHeight(labelPaint) / 2f, labelPaint);
            } else if (!label.isEmpty() && H - d > Ink.capHeight(labelPaint) * 2) {
                String l = Ink.fitLine(labelPaint, label, W, 0.8f);
                float lw = Ink.width(labelPaint, l);
                canvas.drawText(l, cx - lw / 2f, cy + d / 2f + Ink.capHeight(labelPaint) * 2f, labelPaint);
            }
        }

        /** The percentage large, the label quietly beneath it. */
        private void percent(Canvas canvas, float W, float H) {
            String p = pct();
            float cap = Ink.capHeight(pctPaint);
            float labelCap = label.isEmpty() ? 0 : Ink.capHeight(labelPaint);
            float gap = labelCap > 0 ? cap * 0.4f : 0;
            float block = cap + gap + labelCap;
            float k = Math.min(1f, Math.min(H / block, W / Math.max(1f, Ink.width(pctPaint, p))));
            if (k < 1f) {
                pctPaint.setTextSize(pctPaint.getTextSize() * k);
                labelPaint.setTextSize(labelPaint.getTextSize() * k);
                cap *= k;
                gap *= k;
                labelCap = label.isEmpty() ? 0 : Ink.capHeight(labelPaint);
                block = cap + gap + labelCap;
            }
            float top = Ink.alignY(style.valign, 0, H, block);
            float pw = Ink.width(pctPaint, p);
            canvas.drawText(p, Ink.alignX(style.align, 0, W, pw), top + cap, pctPaint);
            if (labelCap > 0) {
                int saved = labelPaint.getColor();
                labelPaint.setColor(style.muted);
                String l = Ink.fitLine(labelPaint, label, W, 0.8f);
                canvas.drawText(l, Ink.alignX(style.align, 0, W, Ink.width(labelPaint, l)), top + cap + gap + labelCap, labelPaint);
                labelPaint.setColor(saved);
            }
        }
    }
}
