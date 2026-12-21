package com.gathin.tvhome.design.widgets;

import android.graphics.Canvas;
import android.graphics.Paint;
import android.text.TextPaint;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.Style;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * {@code quakes}: USGS past-day earthquakes at or above {@code minMagnitude}, newest first.
 * {@code ticker}: "M 4.6 · 80 km SSW of Tual, Indonesia · 12 min ago" scrolling past a label
 * chip; {@code list}: magnitude, place and age in aligned columns.
 */
final class QuakesWidget extends FeedWidget {

    private static final long CACHE_MS = 10 * 60_000L;

    private final double minMagnitude;
    private final int count;
    private List<Feeds.Quake> quakes = new ArrayList<>();

    // list layout
    private final List<Row> rows = new ArrayList<>();
    private Paint rule;
    private float hair;

    private static final class Row {
        String mag, place, age;
        float y, magX, placeX, ageX, base;
        TextPaint magPaint, placePaint, agePaint;
    }

    QuakesWidget(WidgetNode node, Style style, DesignContext ctx) {
        super(node, style, ctx, style.prop("style", "list"));
        minMagnitude = Math.max(0, style.prop("minMagnitude", 2.5));
        count = Math.max(1, Math.min(30, style.prop("count", 6)));
    }

    @Override
    void onStart() {
        super.onStart();
        String url = Feeds.quakesUrl(minMagnitude);
        String key = "usgs-" + url.substring(url.lastIndexOf('/') + 1);
        every(CACHE_MS, () -> load(url, CACHE_MS, key, body -> {
            List<Feeds.Quake> q = Feeds.parseQuakes(body, minMagnitude, count);
            return q.isEmpty() ? null : q;
        }, q -> {
            quakes = q;
            dataReady();
        }));
        everyMinute(() -> {
            if (hasData) relayout();
        });
    }

    @Override
    void layout(float w, float h) {
        if (quakes.isEmpty()) return;
        long now = System.currentTimeMillis();
        Locale loc = Locale.getDefault();
        if (tickerStyle) {
            TextPaint ink = DataInk.text(style.font, style.color);
            TextPaint meta = DataInk.text(style.font, metaColor());
            List<List<DataInk.Run>> items = new ArrayList<>();
            for (Feeds.Quake q : quakes) {
                items.add(DataInk.runs(style.font.apply(q.magnitudeLabel(loc)), ink, DataInk.DOT, meta,
                        style.font.apply(q.place), ink, DataInk.DOT, meta, style.font.apply(Feeds.ago(now, q.time)), meta));
            }
            layoutTicker(w, h, items);
            return;
        }
        layoutList(w, h, now, loc);
    }

    private void layoutList(float w, float h, long now, Locale loc) {
        rows.clear();
        TextPaint mag = DataInk.text(style.font, style.accent);
        TextPaint ink = DataInk.text(style.font, style.color);
        TextPaint age = DataInk.text(style.font2, style.muted);
        rule = DataInk.fill(DataInk.alpha(style.muted, 0.4f));
        hair = Math.max(1f, ctx.px(1));
        float lineH = DataInk.lineHeight(ink);
        float rowH = lineH + ctx.px(14);
        int fit = Math.max(1, (int) Math.floor(h / rowH));
        float magW = 0, ageW = 0;
        List<Feeds.Quake> shown = quakes.subList(0, Math.min(fit, quakes.size()));
        for (Feeds.Quake q : shown) {
            magW = Math.max(magW, DataInk.width(mag, magnitude(q, loc)));
            ageW = Math.max(ageW, DataInk.width(age, style.font2.apply(Feeds.ago(now, q.time))));
        }
        float gap = ctx.px(20);
        float placeW = w - magW - gap - ageW - gap;
        boolean withAge = placeW > w * 0.35f;
        if (!withAge) placeW = w - magW - gap;
        for (int i = 0; i < shown.size(); i++) {
            Feeds.Quake q = shown.get(i);
            Row r = new Row();
            r.y = i * rowH;
            r.base = DataInk.baseline(ink, r.y + ctx.px(7));
            r.mag = magnitude(q, loc);
            r.magPaint = mag;
            r.magX = magW - DataInk.width(mag, r.mag);
            r.place = DataInk.truncate(ink, style.font.apply(q.place), placeW);
            r.placePaint = ink;
            r.placeX = magW + gap;
            if (withAge) {
                r.age = style.font2.apply(Feeds.ago(now, q.time));
                r.agePaint = age;
                r.ageX = w - DataInk.width(age, r.age);
            }
            rows.add(r);
        }
    }

    /** Bare magnitude for the list column ("4.6"), tabular via right alignment. */
    private static String magnitude(Feeds.Quake q, Locale loc) {
        return q.magnitudeLabel(loc).substring(2);
    }

    @Override
    void draw(Canvas c, float w, float h) {
        if (tickerStyle) {
            drawTicker(c, w, h);
            return;
        }
        for (int i = 0; i < rows.size(); i++) {
            Row r = rows.get(i);
            if (i > 0) c.drawRect(0, r.y - hair / 2, w, r.y + hair / 2, rule);
            c.drawText(r.mag, r.magX, r.base, r.magPaint);
            c.drawText(r.place, r.placeX, r.base, r.placePaint);
            if (r.age != null) c.drawText(r.age, r.ageX, r.base, r.agePaint);
        }
    }
}
