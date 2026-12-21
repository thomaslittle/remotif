package com.gathin.tvhome.design.widgets;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.text.TextPaint;
import android.view.View;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DesignWidget;
import com.gathin.tvhome.design.Style;

import java.time.LocalTime;
import java.time.ZonedDateTime;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Locale;

/**
 * {@code worldclock}: other zones as an inline {@code row}, a {@code stack} of label/time lines,
 * or a departure {@code board} of equal cells split by hairlines, with the time separator in accent.
 * Cities on another calendar day carry a small +1 / −1.
 */
final class WorldClockWidget extends TickingWidget {
    static DesignWidget create(WidgetNode node, Style style, DesignContext ctx) {
        return new WorldClockWidget(style, ctx);
    }

    private final List<Zones.Zone> zones;
    private final boolean h24;
    private final ZonesView view;

    private WorldClockWidget(Style style, DesignContext ctx) {
        super(ctx, style);
        zones = Zones.parse(style.props("zones").isEmpty()
                ? Collections.unmodifiableList(Arrays.asList(
                        "London=Europe/London", "Tokyo=Asia/Tokyo")) : style.props("zones"));
        h24 = ClockText.is24(style.prop("format", "24h"));
        view = new ZonesView(ctx.android(), style, style.prop("style", "row"), zones.size());
        for (int i = 0; i < zones.size(); i++) view.labels[i] = style.font2.apply(zones.get(i).label);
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
        ZonedDateTime local = ZonedDateTime.now();
        StringBuilder description = new StringBuilder();
        for (int i = 0; i < zones.size(); i++) {
            Zones.Zone z = zones.get(i);
            LocalTime t = local.withZoneSameInstant(z.id).toLocalTime();
            view.hours[i] = ClockText.hours(t, h24);
            view.minutes[i] = ClockText.minutes(t);
            view.meridiem[i] = h24 ? null : style.font2.apply(ClockText.meridiem(t, Locale.getDefault()));
            int offset = Zones.dayOffset(local, z.id);
            view.offsets[i] = offset == 0 ? null : (offset > 0 ? "+1" : "−1");
            description.append(z.label).append(' ').append(ClockText.time(t, h24)).append(". ");
        }
        view.setContentDescription(description);
        view.invalidate();
    }

    static final class ZonesView extends View {
        private final Style style;
        private final String look;
        final String[] labels, hours, minutes, meridiem, offsets;
        private final TextPaint label, time, sep, small;
        private final Paint rule;

        ZonesView(Context c, Style style, String look, int n) {
            super(c);
            this.style = style;
            this.look = look;
            labels = new String[n];
            hours = new String[n];
            minutes = new String[n];
            meridiem = new String[n];
            offsets = new String[n];
            label = Ink.paint(style.font2, style.muted);
            time = Ink.figures(style.font, style.font.sizePx, style.color);
            sep = Ink.figures(style.font, style.font.sizePx, "board".equals(look) ? style.accent : style.color);
            small = Ink.paint(style.font2, style.muted);
            rule = Ink.fill(Colors.fade(style.muted, 0.45f));
        }

        private float timeWidth(int i) {
            float w = Ink.width(time, hours[i]) + time.measureText(":") + Ink.width(time, minutes[i]);
            if (meridiem[i] != null) w += small.getTextSize() * 0.3f + Ink.width(small, meridiem[i]);
            return w;
        }

        private float labelWidth(int i) {
            float w = Ink.width(label, labels[i]);
            if (offsets[i] != null) w += label.getTextSize() * 0.5f + Ink.width(small, offsets[i]);
            return w;
        }

        /** Draws the time with its colon optically centered; returns the end x. */
        private float drawTime(Canvas canvas, int i, float x, float base) {
            float capH = Ink.figureHeight(time);
            canvas.drawText(hours[i], x, base, time);
            x += time.measureText(hours[i]);
            float shift = -capH / 2f - Ink.glyphCenter(sep, ":");
            canvas.drawText(":", x, base + shift, sep);
            x += time.measureText(":");
            canvas.drawText(minutes[i], x, base, time);
            x += time.measureText(minutes[i]);
            if (meridiem[i] != null) {
                x += small.getTextSize() * 0.3f;
                canvas.drawText(meridiem[i], x, base, small);
                x += Ink.width(small, meridiem[i]);
            }
            return x;
        }

        private void drawLabel(Canvas canvas, int i, float x, float base) {
            canvas.drawText(labels[i], x, base, label);
            if (offsets[i] != null) {
                float ox = x + Ink.width(label, labels[i]) + label.getTextSize() * 0.5f;
                canvas.drawText(offsets[i], ox, base, small);
            }
        }

        private void sizes(float k) {
            time.setTextSize(style.font.sizePx * k);
            sep.setTextSize(style.font.sizePx * k);
            label.setTextSize(style.font2.sizePx * Math.max(0.8f, k));
            small.setTextSize(label.getTextSize() * 0.85f);
        }

        @Override
        protected void onDraw(Canvas canvas) {
            float W = getWidth(), H = getHeight();
            int n = labels.length;
            if (W <= 0 || H <= 0 || n == 0 || hours[0] == null) return;
            switch (look) {
                case "stack" -> stack(canvas, W, H, n);
                case "board" -> board(canvas, W, H, n);
                default -> row(canvas, W, H, n);
            }
        }

        /** LABEL 14:05   LABEL 23:05 — pairs share a baseline, spaced evenly and aligned. */
        private void row(Canvas canvas, float W, float H, int n) {
            sizes(1f);
            float pairGap = style.font.sizePx * 0.35f, gap = style.font.sizePx * 1.2f;
            float total = 0;
            for (int i = 0; i < n; i++) total += labelWidth(i) + pairGap + timeWidth(i);
            total += gap * (n - 1);
            float k = Math.min(1f, W / Math.max(1f, total));
            float capFit = H / Math.max(1f, Ink.figureHeight(time));
            k = Math.min(k, capFit * 0.9f);
            if (k < 1f) {
                sizes(k);
                pairGap *= k;
                gap *= k;
                total *= k;
            }
            float x = Ink.alignX(style.align, 0, W, total);
            float base = H / 2f + Ink.figureHeight(time) / 2f;
            for (int i = 0; i < n; i++) {
                drawLabel(canvas, i, x, base);
                x += labelWidth(i) + pairGap;
                x = drawTime(canvas, i, x, base) + gap;
            }
        }

        /** One zone per line: label at the start, time at the end. */
        private void stack(Canvas canvas, float W, float H, int n) {
            float line = H / n;
            sizes(Math.min(1f, line * 0.62f / Math.max(1f, style.font.sizePx * 0.72f)));
            for (int i = 0; i < n; i++) {
                float base = line * (i + 0.5f) + Ink.figureHeight(time) / 2f;
                drawLabel(canvas, i, 0, base);
                float tw = timeWidth(i);
                drawTime(canvas, i, W - tw, base);
                if (i < n - 1) canvas.drawRect(0, line * (i + 1), W, line * (i + 1) + 1, rule);
            }
        }

        /** Equal cells split by hairlines: muted city label at the start, time at the end. */
        private void board(Canvas canvas, float W, float H, int n) {
            float cell = W / n;
            float inner = cell * 0.08f;
            float k = 1f;
            for (int pass = 0; pass < 3; pass++) {
                sizes(k);
                float worst = 0;
                for (int i = 0; i < n; i++) worst = Math.max(worst, labelWidth(i) + timeWidth(i) + inner * 3);
                float capFit = H * 0.8f / Math.max(1f, Ink.figureHeight(time));
                float next = Math.min(k * Math.min(1f, cell / Math.max(1f, worst)), k * Math.min(1f, capFit));
                if (next >= k * 0.995f) break;
                k = next;
            }
            float base = H / 2f + Ink.figureHeight(time) / 2f;
            for (int i = 0; i < n; i++) {
                float left = cell * i, right = left + cell;
                drawLabel(canvas, i, left + (i == 0 ? 0 : inner), base);
                drawTime(canvas, i, right - inner - timeWidth(i) + (i == n - 1 ? inner : 0), base);
                if (i < n - 1) {
                    float x = Math.round(right);
                    canvas.drawRect(x, H * 0.12f, x + 1, H * 0.88f, rule);
                }
            }
        }
    }
}
