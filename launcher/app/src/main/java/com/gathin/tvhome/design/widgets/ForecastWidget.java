package com.gathin.tvhome.design.widgets;

import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.text.TextPaint;
import android.view.Gravity;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.Style;

import java.time.LocalDate;
import java.time.format.TextStyle;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * {@code forecast}: Open-Meteo daily highs and lows for {@code days} (3–7) days.
 * Styles: {@code columns} (day, optional glyph, high/low), {@code rows} (a table) and
 * {@code bars} (each day's range on the week's temperature scale).
 */
final class ForecastWidget extends DataWidget {

    private final String kind;
    private final int dayCount;
    private WeatherData data;
    private List<WeatherData.Day> days = new ArrayList<>();

    // Layout cache: one entry per day.
    private final List<Cell> cells = new ArrayList<>();
    private Paint track, range, dot;
    private float barH;

    private static final class Cell {
        String label;
        float labelX, labelBase;
        Paint labelPaint;
        List<DataInk.Run> temps;
        float tempsX, tempsTop;
        String cond;
        float condX, condBase;
        Paint condPaint;
        WeatherGlyph glyph;
        float gx, gy;
        RectF trackRect, rangeRect;
        float nowX = Float.NaN;
    }

    ForecastWidget(WidgetNode node, Style style, DesignContext ctx) {
        super(node, style, ctx);
        kind = style.prop("style", "columns");
        dayCount = Math.max(3, Math.min(7, style.prop("days", 5)));
    }

    @Override
    void onStart() {
        DesignContext.Place place = style.place();
        if (place == null) {
            noData();
            return;
        }
        String url = WeatherData.url(place.latitude, place.longitude, place.units);
        String key = WeatherData.cacheKey(place.latitude, place.longitude, place.units);
        every(WeatherWidget.REFRESH_MS, () -> load(url, WeatherWidget.REFRESH_MS, key, WeatherData::parse, d -> {
            List<WeatherData.Day> next = d.from(LocalDate.now(), dayCount);
            if (next.size() < 2) return;
            data = d;
            days = next;
            dataReady();
        }));
        // Roll the first column over at midnight from the cached forecast.
        everyMinute(() -> {
            if (data == null) return;
            List<WeatherData.Day> next = data.from(LocalDate.now(), dayCount);
            if (!next.isEmpty() && !days.isEmpty() && !next.get(0).date.equals(days.get(0).date) && next.size() >= 2) {
                days = next;
                relayout();
            }
        });
    }

    /** Day icons hold a still frame: a row of animations would cost every frame for little gain. */
    private WeatherGlyph glyph(int code, float size) {
        WeatherGlyph icon = WeatherGlyph.icon(view.getContext(), style.prop("icons", ""),
                WeatherData.sky(code), true, code, size, view, false);
        return icon != null ? icon
                : WeatherGlyph.build(WeatherData.sky(code), true, size, style.color, style.accent, style.muted);
    }

    private String dayLabel(WeatherData.Day d, boolean narrow) {
        Locale loc = Locale.getDefault();
        if (!narrow && d.date.equals(LocalDate.now())) return "Today";
        return d.date.getDayOfWeek().getDisplayName(narrow ? TextStyle.NARROW : TextStyle.SHORT, loc).replace(".", "");
    }

    @Override
    void layout(float w, float h) {
        cells.clear();
        if (kind.equals("rows")) layoutRows(w, h, false);
        else if (kind.equals("bars")) layoutRows(w, h, true);
        else layoutColumns(w, h);
    }

    private void layoutColumns(float w, float h) {
        int n = days.size();
        float cw = w / n;
        float inset = ctx.px(4);
        TextPaint label = DataInk.text(style.font2, style.muted);
        TextPaint hi = DataInk.text(style.font, style.color);
        TextPaint lo = DataInk.text(style.font, style.muted);
        float lh2 = DataInk.lineHeight(label);
        float gap = ctx.px(8);
        // Shrink the temperatures a little before giving up on the low.
        boolean showLow = true;
        for (int pass = 0; pass < 6; pass++) {
            float worst = 0;
            for (WeatherData.Day d : days) worst = Math.max(worst, DataInk.width(hi, WeatherData.degrees(d.high) + " " + WeatherData.degrees(d.low)));
            if (worst <= cw - inset * 2) break;
            if (pass == 5) showLow = false;
            else {
                hi.setTextSize(hi.getTextSize() * 0.94f);
                lo.setTextSize(hi.getTextSize());
            }
        }
        float lhT = DataInk.lineHeight(hi);
        float glyphS = Math.min(cw * 0.42f, lhT * 1.15f);
        boolean glyphs = h >= lh2 + gap + glyphS + gap + lhT;
        float blockH = lh2 + gap + (glyphs ? glyphS + gap : 0) + lhT;
        float top = DataInk.top(style.valign, h, Math.min(h, blockH));
        boolean narrow = false;
        for (WeatherData.Day d : days) if (DataInk.width(label, style.font2.apply(dayLabel(d, false))) > cw - inset * 2) narrow = true;
        for (int i = 0; i < n; i++) {
            WeatherData.Day d = days.get(i);
            Cell cell = new Cell();
            float x0 = i * cw;
            cell.label = style.font2.apply(dayLabel(d, narrow));
            cell.labelPaint = d.date.equals(LocalDate.now()) ? DataInk.text(style.font2, style.color) : label;
            cell.labelX = x0 + alignIn(cw, DataInk.width(cell.labelPaint, cell.label), inset);
            cell.labelBase = DataInk.baseline(label, top);
            float y = top + lh2 + gap;
            if (glyphs) {
                cell.glyph = glyph(d.code, glyphS);
                cell.gx = x0 + alignIn(cw, glyphS, inset) + glyphS / 2f;
                cell.gy = y + glyphS / 2f;
                y += glyphS + gap;
            }
            cell.temps = showLow
                    ? DataInk.runs(WeatherData.degrees(d.high), hi, " " + WeatherData.degrees(d.low), lo)
                    : DataInk.runs(WeatherData.degrees(d.high), hi);
            cell.tempsX = x0 + alignIn(cw, DataInk.width(cell.temps), inset);
            cell.tempsTop = y;
            cells.add(cell);
        }
    }

    private float alignIn(float cw, float contentW, float inset) {
        if (style.align == Gravity.CENTER_HORIZONTAL) return (cw - contentW) / 2f;
        if (style.align == Gravity.END) return cw - contentW - inset;
        return inset;
    }

    /** rows: day · glyph · condition · high low;  bars: day · low ━━━━ high. */
    private void layoutRows(float w, float h, boolean bars) {
        int n = days.size();
        TextPaint label = DataInk.text(style.font2, style.color);
        TextPaint cond = DataInk.text(style.font2, style.muted);
        TextPaint hi = DataInk.text(style.font, style.color);
        TextPaint lo = DataInk.text(style.font, style.muted);
        float lhT = DataInk.lineHeight(hi);
        float rowH = Math.min(h / n, lhT * 1.9f);
        if (rowH < lhT) {
            float s = rowH / lhT;
            hi.setTextSize(hi.getTextSize() * s);
            lo.setTextSize(hi.getTextSize());
            lhT = DataInk.lineHeight(hi);
        }
        float top0 = DataInk.top(style.valign, h, rowH * n);
        float labelW = 0;
        for (WeatherData.Day d : days) labelW = Math.max(labelW, DataInk.width(label, style.font2.apply(dayLabel(d, false))));
        float gap = ctx.px(16);
        float tempW = 0;
        for (WeatherData.Day d : days) {
            tempW = Math.max(tempW, DataInk.width(hi, WeatherData.degrees(d.high)));
            tempW = Math.max(tempW, DataInk.width(lo, WeatherData.degrees(d.low)));
        }
        double weekMin = Double.MAX_VALUE, weekMax = -Double.MAX_VALUE;
        for (WeatherData.Day d : days) {
            weekMin = Math.min(weekMin, d.low);
            weekMax = Math.max(weekMax, d.high);
        }
        float glyphS = Math.min(rowH * 0.62f, lhT);
        barH = Math.max(2f, ctx.px(6));
        track = DataInk.fill(DataInk.alpha(style.muted, 0.45f));
        range = DataInk.fill(style.accent);
        dot = DataInk.fill(style.color);
        for (int i = 0; i < n; i++) {
            WeatherData.Day d = days.get(i);
            Cell cell = new Cell();
            float top = top0 + i * rowH;
            float mid = top + rowH / 2f;
            cell.label = style.font2.apply(dayLabel(d, false));
            cell.labelPaint = label;
            cell.labelX = 0;
            cell.labelBase = mid + capCenter(label);
            float x = labelW + gap;
            if (bars) {
                String loS = WeatherData.degrees(d.low), hiS = WeatherData.degrees(d.high);
                float trackL = x + tempW + gap * 0.75f, trackR = w - tempW - gap * 0.75f;
                cell.temps = DataInk.runs(loS, lo);
                cell.tempsX = x + tempW - DataInk.width(lo, loS);
                cell.tempsTop = mid - lhT / 2f;
                cell.cond = hiS;
                cell.condPaint = hi;
                cell.condX = trackR + gap * 0.75f;
                cell.condBase = DataInk.baseline(hi, mid - lhT / 2f);
                if (trackR - trackL > ctx.px(24)) {
                    double span = Math.max(1, weekMax - weekMin);
                    float l = (float) (trackL + (d.low - weekMin) / span * (trackR - trackL));
                    float r = (float) (trackL + (d.high - weekMin) / span * (trackR - trackL));
                    if (r - l < barH) r = l + barH;
                    cell.trackRect = new RectF(trackL, mid - barH / 2, trackR, mid + barH / 2);
                    cell.rangeRect = new RectF(l, mid - barH / 2, r, mid + barH / 2);
                    if (i == 0 && d.date.equals(LocalDate.now()) && data.hasCurrent()) {
                        double t = Math.max(d.low, Math.min(d.high, data.temperature));
                        cell.nowX = (float) (trackL + (t - weekMin) / span * (trackR - trackL));
                    }
                }
            } else {
                cell.glyph = glyph(d.code, glyphS);
                cell.gx = x + glyphS / 2f;
                cell.gy = mid;
                x += glyphS + gap;
                String hiS = WeatherData.degrees(d.high), loS = WeatherData.degrees(d.low);
                cell.temps = DataInk.runs(hiS, hi, "  " + loS, lo);
                float tw = DataInk.width(cell.temps);
                cell.tempsX = w - tw;
                cell.tempsTop = mid - lhT / 2f;
                float room = cell.tempsX - gap - x;
                String c = style.font2.apply(WeatherData.describe(d.code));
                if (DataInk.width(cond, c) > room) c = style.font2.apply(WeatherData.describeShort(d.code));
                if (room > ctx.px(40) && DataInk.width(cond, c) <= room) {
                    cell.cond = c;
                    cell.condPaint = cond;
                    cell.condX = x;
                    cell.condBase = mid + capCenter(cond);
                }
            }
            cells.add(cell);
        }
    }

    /** Offset from a row's middle to a baseline that optically centres capitals. */
    private static float capCenter(Paint p) {
        return DataInk.capHeight(p) / 2f;
    }

    @Override
    void draw(Canvas c, float w, float h) {
        for (Cell cell : cells) {
            c.drawText(cell.label, cell.labelX, cell.labelBase, cell.labelPaint);
            if (cell.glyph != null) cell.glyph.draw(c, cell.gx, cell.gy);
            if (cell.trackRect != null) {
                float r = barH / 2;
                c.drawRoundRect(cell.trackRect, r, r, track);
                c.drawRoundRect(cell.rangeRect, r, r, range);
                if (!Float.isNaN(cell.nowX)) {
                    c.drawCircle(cell.nowX, cell.trackRect.centerY(), barH * 1.1f, dot);
                }
            }
            if (cell.temps != null) DataInk.drawRuns(c, cell.temps, cell.tempsX, cell.tempsTop);
            if (cell.cond != null) c.drawText(cell.cond, cell.condX, cell.condBase, cell.condPaint);
        }
    }
}
