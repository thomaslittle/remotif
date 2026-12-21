package com.gathin.tvhome.design.widgets;

import android.graphics.Canvas;
import android.graphics.DashPathEffect;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.text.TextPaint;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.Style;

import java.time.Instant;
import java.time.LocalDate;
import java.time.ZoneId;
import java.time.format.DateTimeFormatter;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * {@code sun}: NOAA sunrise, sunset and daylight at the design's place, computed locally.
 * {@code arc}: the day as a semicircle over a horizon with the sun placed by the clock (and a
 * shallow night arc below the horizon after dark); {@code line}: "SUNRISE 07:12 · SUNSET 18:14".
 */
final class SunWidget extends DataWidget {

    private final boolean arc;
    private final boolean h24;
    private DesignContext.Place place;

    // State, refreshed every minute.
    private int kind;
    private long rise, set, prevSet, nextRise;
    private boolean daytime;
    private float dayFraction, nightFraction;

    // Layout cache.
    private List<DataInk.Run> runs;
    private float runsX, runsY;
    private String status, riseText, setText, riseLabel, setLabel;
    private TextPaint statusPaint, timePaint, labelPaint;
    private float statusX, statusBase, riseX, setX, timeBase, labelBase;
    private float acx, acy, arx, ary;
    private Paint arcPaint, travelPaint, horizonPaint, sunPaint, haloPaint, nightDot;
    private Path nightArc;

    SunWidget(WidgetNode node, Style style, DesignContext ctx) {
        super(node, style, ctx);
        arc = !"line".equals(style.prop("style", "arc"));
        h24 = !"12h".equals(style.prop("format", "24h"));
    }

    @Override
    void onStart() {
        place = style.place();
        if (place == null) {
            noData();
            return;
        }
        compute();
        dataReady();
        everyMinute(() -> {
            compute();
            relayout();
        });
    }

    private void compute() {
        ZoneId zone = ZoneId.systemDefault();
        long now = System.currentTimeMillis();
        LocalDate today = Instant.ofEpochMilli(now).atZone(zone).toLocalDate();
        Astro.SunDay d = day(today, zone);
        kind = d.kind;
        if (kind != Astro.SunDay.NORMAL) {
            daytime = kind == Astro.SunDay.POLAR_DAY;
            return;
        }
        if (now < d.sunrise) {
            Astro.SunDay y = day(today.minusDays(1), zone);
            daytime = false;
            rise = d.sunrise;
            set = d.sunset;
            prevSet = y.kind == Astro.SunDay.NORMAL ? y.sunset : d.sunrise - 12 * 3_600_000L;
            nextRise = d.sunrise;
        } else if (now <= d.sunset) {
            daytime = true;
            rise = d.sunrise;
            set = d.sunset;
            dayFraction = (float) (now - rise) / Math.max(1, set - rise);
        } else {
            Astro.SunDay t = day(today.plusDays(1), zone);
            daytime = false;
            prevSet = d.sunset;
            if (t.kind == Astro.SunDay.NORMAL) {
                rise = t.sunrise;
                set = t.sunset;
            } else {
                rise = d.sunrise;
                set = d.sunset;
            }
            nextRise = t.kind == Astro.SunDay.NORMAL ? t.sunrise : d.sunrise + 86_400_000L;
        }
        if (!daytime) nightFraction = (float) (now - prevSet) / Math.max(1, nextRise - prevSet);
    }

    private Astro.SunDay day(LocalDate date, ZoneId zone) {
        int offset = zone.getRules().getOffset(date.atTime(12, 0).atZone(zone).toInstant()).getTotalSeconds() / 60;
        return Astro.sun(date, place.latitude, place.longitude, offset);
    }

    private String time(long millis, boolean compact) {
        String pattern = h24 ? "HH:mm" : compact ? "h:mm" : "h:mm a";
        return DateTimeFormatter.ofPattern(pattern, Locale.getDefault())
                .format(Instant.ofEpochMilli(millis).atZone(ZoneId.systemDefault()));
    }

    private String[] statusCandidates() {
        long now = System.currentTimeMillis();
        if (kind == Astro.SunDay.POLAR_DAY) return new String[] {"Midnight sun", "Sun up all day"};
        if (kind == Astro.SunDay.POLAR_NIGHT) return new String[] {"Polar night", "No sunrise today"};
        if (daytime) {
            String d = Feeds.duration(set - now);
            return new String[] {d + " of daylight left", d + " of light left", d + " left", d};
        }
        String d = Feeds.duration(nextRise - now);
        return new String[] {"Sunrise in " + d, "Rise in " + d, d};
    }

    @Override
    void layout(float w, float h) {
        runs = null;
        status = null;
        nightArc = null;
        if (arc) layoutArc(w, h);
        else layoutLine(w, h);
    }

    private void layoutLine(float w, float h) {
        DesignContext.Font f = style.font;
        TextPaint ink = DataInk.text(f, style.color);
        TextPaint dim = DataInk.text(f, style.muted);
        List<List<DataInk.Run>> c = new ArrayList<>();
        if (kind != Astro.SunDay.NORMAL) {
            for (String s : statusCandidates()) c.add(DataInk.runs(f.apply(s), ink));
        } else {
            String r = time(rise, false), s = time(set, false);
            String rc = time(rise, true), sc = time(set, true);
            String sunrise = f.apply("Sunrise "), sunset = f.apply("Sunset ");
            String left = statusCandidates()[1];
            c.add(DataInk.runs(sunrise, dim, r, ink, DataInk.DOT, dim, sunset, dim, s, ink, DataInk.DOT, dim, f.apply(left), dim));
            c.add(DataInk.runs(sunrise, dim, r, ink, DataInk.DOT, dim, sunset, dim, s, ink));
            c.add(DataInk.runs(f.apply("Rise "), dim, r, ink, DataInk.DOT, dim, f.apply("Set "), dim, s, ink));
            if (ink.hasGlyph("↑") && ink.hasGlyph("↓")) {
                c.add(DataInk.runs("↑ ", dim, r, ink, "   ↓ ", dim, s, ink));
                c.add(DataInk.runs("↑ ", dim, rc, ink, "  ↓ ", dim, sc, ink));
            }
            c.add(DataInk.runs(f.apply("Rise "), dim, rc, ink, DataInk.DOT, dim, f.apply("Set "), dim, sc, ink));
            c.add(DataInk.runs(rc, ink, " – ", dim, sc, ink));
        }
        @SuppressWarnings("unchecked")
        List<DataInk.Run>[] arr = c.toArray(new List[0]);
        runs = DataInk.fitRuns(w, arr);
        runsX = DataInk.left(style.align, w, DataInk.width(runs));
        runsY = DataInk.top(style.valign, h, DataInk.height(runs));
    }

    private void layoutArc(float w, float h) {
        statusPaint = DataInk.text(style.font2, style.muted);
        timePaint = DataInk.text(style.font, style.color);
        labelPaint = DataInk.text(style.font2, style.muted);
        float lhS = DataInk.lineHeight(statusPaint);
        float lhT = DataInk.lineHeight(timePaint);
        float gap = ctx.px(8);
        float dotR = Math.max(3f, ctx.px(7));
        boolean labels = h >= lhS + gap + ctx.px(40) + gap + lhT + lhS + dotR;
        float bottomH = lhT + (labels ? lhS : 0);
        float arcTop = lhS + gap + dotR;
        float horizonY = h - bottomH - gap;
        float maxR = horizonY - arcTop;
        String rT = kind == Astro.SunDay.NORMAL ? time(rise, false) : "";
        String sT = kind == Astro.SunDay.NORMAL ? time(set, false) : "";
        float timeW = Math.max(DataInk.width(timePaint, rT), DataInk.width(timePaint, sT));
        if (timeW > w * 0.48f) {
            rT = time(rise, true);
            sT = time(set, true);
            timeW = Math.max(DataInk.width(timePaint, rT), DataInk.width(timePaint, sT));
        }
        // A semi-ellipse: as tall as the box allows, as wide as the times at its feet allow.
        ary = Math.max(ctx.px(12), maxR);
        arx = Math.max(ary, Math.min(w / 2f - dotR, (w - timeW) / 2f));
        if (arx > ary * 2.4f) arx = ary * 2.4f;
        acx = w / 2f;
        acy = horizonY;
        status = DataInk.fit(statusPaint, w, applyAll(style.font2, statusCandidates()));
        statusX = DataInk.left(style.align, w, DataInk.width(statusPaint, status));
        statusBase = DataInk.baseline(statusPaint, Math.max(0, acy - ary - dotR - gap - lhS));
        riseText = rT;
        setText = sT;
        // Times centred under the arc's ends, kept inside the box.
        riseX = clamp(acx - arx - DataInk.width(timePaint, rT) / 2f, 0, w - DataInk.width(timePaint, rT));
        setX = clamp(acx + arx - DataInk.width(timePaint, sT) / 2f, 0, w - DataInk.width(timePaint, sT));
        timeBase = DataInk.baseline(timePaint, horizonY + gap);
        riseLabel = labels ? style.font2.apply("Sunrise") : null;
        setLabel = labels ? style.font2.apply("Sunset") : null;
        labelBase = DataInk.baseline(labelPaint, horizonY + gap + lhT);

        float stroke = Math.max(1f, ctx.px(1.5));
        arcPaint = DataInk.stroke(DataInk.alpha(style.muted, daytime ? 0.9f : 0.6f), stroke);
        if (!daytime) arcPaint.setPathEffect(new DashPathEffect(new float[] {ctx.px(2), ctx.px(6)}, 0));
        travelPaint = DataInk.stroke(style.accent, Math.max(1.5f, ctx.px(3)));
        String progressStart=style.prop("progressStart",""),progressEnd=style.prop("progressEnd","");
        if(!progressStart.isEmpty() || !progressEnd.isEmpty())travelPaint.setShader(new android.graphics.LinearGradient(
                acx-arx,0,acx+arx,0,ctx.color(progressStart,style.accent),ctx.color(progressEnd,style.accent),android.graphics.Shader.TileMode.CLAMP));
        horizonPaint = DataInk.stroke(DataInk.alpha(style.muted, 0.8f), Math.max(1f, ctx.px(1)));
        horizonPaint.setStrokeCap(Paint.Cap.BUTT);
        sunPaint = DataInk.fill(style.accent);
        haloPaint = DataInk.fill(DataInk.alpha(style.accent, 0.22f));
        nightDot = DataInk.fill(style.muted);
        if (!daytime && kind == Astro.SunDay.NORMAL) {
            float depth = Math.min(ary * 0.3f, ctx.px(8));
            nightArc = new Path();
            nightArc.addArc(new RectF(acx - arx, acy - depth, acx + arx, acy + depth), 0, 180);
        }
    }

    private static String[] applyAll(DesignContext.Font f, String[] in) {
        String[] out = new String[in.length];
        for (int i = 0; i < in.length; i++) out[i] = f.apply(in[i]);
        return out;
    }

    private static float clamp(float v, float lo, float hi) {
        return Math.max(lo, Math.min(hi, v));
    }

    @Override
    void draw(Canvas c, float w, float h) {
        if (runs != null) {
            DataInk.drawRuns(c, runs, runsX, runsY);
            return;
        }
        RectF oval = new RectF(acx - arx, acy - ary, acx + arx, acy + ary);
        c.drawLine(0, acy, w, acy, horizonPaint);
        c.drawArc(oval, 180, 180, false, arcPaint);
        if (kind == Astro.SunDay.POLAR_DAY) {
            c.drawArc(oval, 180, 180, false, travelPaint);
            drawSun(c, acx, acy - ary);
        } else if (daytime) {
            float f = clamp(dayFraction, 0, 1);
            c.drawArc(oval, 180, 180 * f, false, travelPaint);
            double a = Math.PI * (1 - f);
            drawSun(c, acx + (float) Math.cos(a) * arx, acy - (float) Math.sin(a) * ary);
        } else if (nightArc != null) {
            // Below the horizon the sun travels back from west to east along a shallow arc.
            c.drawPath(nightArc, arcPaint);
            float depth = Math.min(ary * 0.3f, ctx.px(8));
            double a = Math.PI * clamp(nightFraction, 0, 1);
            float x = acx + (float) Math.cos(a) * arx, y = acy + (float) Math.sin(a) * depth;
            c.drawCircle(x, y, Math.max(2f, ctx.px(4)), nightDot);
        }
        if (status != null) c.drawText(status, statusX, statusBase, statusPaint);
        if (!riseText.isEmpty()) {
            c.drawText(riseText, riseX, timeBase, timePaint);
            c.drawText(setText, setX, timeBase, timePaint);
            if (riseLabel != null) {
                c.drawText(riseLabel, clamp(acx - arx - DataInk.width(labelPaint, riseLabel) / 2f, 0, w), labelBase, labelPaint);
                float sw = DataInk.width(labelPaint, setLabel);
                c.drawText(setLabel, clamp(acx + arx - sw / 2f, 0, w - sw), labelBase, labelPaint);
            }
        }
    }

    private void drawSun(Canvas c, float x, float y) {
        float r = Math.max(3f, ctx.px(7));
        c.drawCircle(x, y, r * 2.1f, haloPaint);
        c.drawCircle(x, y, r, sunPaint);
    }
}
