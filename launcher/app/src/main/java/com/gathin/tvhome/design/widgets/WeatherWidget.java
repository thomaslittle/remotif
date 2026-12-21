package com.gathin.tvhome.design.widgets;

import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.text.TextPaint;
import android.view.Gravity;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.Style;

import java.util.ArrayList;
import java.util.List;

/**
 * {@code weather}: Open-Meteo current conditions at the design's place.
 * Styles: {@code large} (hero temperature with a condition column), {@code compact} (one row),
 * {@code line} (one typeset line), {@code glyph} (geometric condition mark beside the temperature).
 */
final class WeatherWidget extends DataWidget {

    static final long REFRESH_MS = 30 * 60_000L;

    private final String kind;
    private final boolean showHighLow, showPlace;
    private WeatherData data;
    private DesignContext.Place place;

    // Layout cache.
    private List<DataInk.Run> lineRuns;
    private float lineX, lineY;
    private TextPaint heroPaint;
    private String hero;
    private float heroX, heroBase;
    private final List<DataInk.Run[]> metaLines = new ArrayList<>();
    private final List<float[]> metaPos = new ArrayList<>();
    private WeatherGlyph glyph;
    private float glyphX, glyphY;
    private List<DataInk.Run> trailing;
    private float trailingX;

    WeatherWidget(WidgetNode node, Style style, DesignContext ctx) {
        super(node, style, ctx);
        kind = style.prop("style", "large");
        showHighLow = style.prop("showHighLow", true);
        showPlace = style.prop("showPlace", true);
    }

    @Override
    void onStart() {
        place = style.place();
        if (place == null) {
            noData();
            return;
        }
        String url = WeatherData.url(place.latitude, place.longitude, place.units);
        String key = WeatherData.cacheKey(place.latitude, place.longitude, place.units);
        every(REFRESH_MS, () -> load(url, REFRESH_MS, key, WeatherData::parse, d -> {
            if (!d.hasCurrent()) return;
            data = WeatherData.previewed(d, ctx.android().getContentResolver());
            dataReady();
        }));
    }

    // ---- strings --------------------------------------------------------------------------------

    private String temp() {
        return WeatherData.degrees(data.temperature);
    }

    private String condition(boolean shortForm) {
        String c = shortForm ? WeatherData.describeShort(data.code) : WeatherData.describe(data.code);
        return c;
    }

    private boolean hasRange() {
        return showHighLow && !Double.isNaN(data.high) && !Double.isNaN(data.low);
    }

    private String range() {
        return "H " + WeatherData.degrees(data.high) + "  L " + WeatherData.degrees(data.low);
    }

    /**
     * Weather icons are static unless the design opts in with {@code props.animateIcons}.
     * Android's animator duration scale of 0 (reduced motion) always wins.
     */
    private boolean iconsAnimate() {
        if (!style.prop("animateIcons", false)) return false;
        try {
            return android.provider.Settings.Global.getFloat(
                    view.getContext().getContentResolver(),
                    android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) != 0f;
        } catch (RuntimeException unavailable) {
            return false;
        }
    }

    /** The condition mark: a Meteocons icon when the design sets {@code icons}. */
    private WeatherGlyph glyph(float size) {
        if (glyph != null) glyph.stop();
        WeatherGlyph icon = WeatherGlyph.icon(view.getContext(), style.prop("icons", ""),
                WeatherData.sky(data.code), data.day, data.code, size, view, iconsAnimate());
        return icon != null ? icon
                : WeatherGlyph.build(WeatherData.sky(data.code), data.day, size, style.color, style.accent, style.muted);
    }

    @Override
    void onStop() {
        if (glyph != null) glyph.stop();
    }

    private String placeName() {
        return showPlace && place != null && place.name != null ? place.name.trim() : "";
    }

    // ---- layout ---------------------------------------------------------------------------------

    @Override
    void layout(float w, float h) {
        metaLines.clear();
        metaPos.clear();
        glyph = null;
        lineRuns = null;
        trailing = null;
        heroPaint = null;
        switch (kind) {
            case "line": layoutLine(w, h); break;
            case "compact": layoutCompact(w, h); break;
            case "glyph": layoutHero(w, h, true); break;
            default: layoutHero(w, h, false); break;
        }
    }

    private void layoutLine(float w, float h) {
        DesignContext.Font f = style.font;
        TextPaint ink = DataInk.text(f, style.color);
        TextPaint dim = DataInk.text(f, style.muted);
        String sep = DataInk.DOT;
        String t = temp(), c = f.apply(condition(false)), cs = f.apply(condition(true));
        String r = hasRange() ? f.apply("H " + WeatherData.degrees(data.high) + " L " + WeatherData.degrees(data.low)) : "";
        String p = f.apply(placeName());
        List<List<DataInk.Run>> cands = new ArrayList<>();
        cands.add(join(ink, dim, sep, p, t, c, r));
        cands.add(join(ink, dim, sep, t, c, r));
        cands.add(join(ink, dim, sep, t, cs, r));
        cands.add(join(ink, dim, sep, p, t, cs));
        cands.add(join(ink, dim, sep, t, cs));
        cands.add(join(ink, dim, sep, t));
        @SuppressWarnings("unchecked")
        List<DataInk.Run>[] arr = cands.toArray(new List[0]);
        lineRuns = DataInk.fitRuns(w, arr);
        float lw = DataInk.width(lineRuns), lh = DataInk.height(lineRuns);
        lineX = DataInk.left(style.align, w, lw);
        lineY = DataInk.top(style.valign, h, lh);
    }

    /** Values in ink, separators in muted; empty parts skipped. */
    static List<DataInk.Run> join(Paint ink, Paint dim, String sep, String... parts) {
        List<DataInk.Run> out = new ArrayList<>();
        for (String part : parts) {
            if (part == null || part.isEmpty()) continue;
            if (!out.isEmpty()) out.add(new DataInk.Run(sep, dim));
            out.add(new DataInk.Run(part, ink));
        }
        return out;
    }

    private void layoutCompact(float w, float h) {
        TextPaint tp = DataInk.text(style.font, style.color);
        TextPaint label = DataInk.text(style.font2, style.color);
        TextPaint dim = DataInk.text(style.font2, style.muted);
        float rowH = DataInk.lineHeight(tp);
        float glyphS = Math.min(rowH * 1.05f, h);
        float gap = ctx.px(14);
        String t = temp();
        float tw = DataInk.width(tp, t);
        String r = hasRange() ? style.font2.apply(range()) : "";
        String c = style.font2.apply(condition(false)), cs = style.font2.apply(condition(true));
        float fixed = glyphS + gap * 0.7f + tw;
        float rw = r.isEmpty() ? 0 : DataInk.width(dim, r);
        // Drop pieces until the row fits: long condition → short → no range → no condition.
        String cond = c;
        boolean withRange = !r.isEmpty();
        if (fixed + gap + DataInk.width(label, cond) + (withRange ? gap * 1.5f + rw : 0) > w) cond = cs;
        if (fixed + gap + DataInk.width(label, cond) + (withRange ? gap * 1.5f + rw : 0) > w) withRange = false;
        if (fixed + gap + DataInk.width(label, cond) > w) cond = DataInk.truncate(label, cond, Math.max(0, w - fixed - gap));
        boolean withGlyph = fixed <= w;
        float top = style.valign == Gravity.BOTTOM ? h - rowH : (h - rowH) / 2f;
        float groupW = (withGlyph ? glyphS + gap * 0.7f : 0) + tw + (cond.isEmpty() ? 0 : gap + DataInk.width(label, cond));
        boolean spread = style.align == Gravity.START && withRange;
        float total = groupW + (withRange ? gap * 1.5f + rw : 0);
        float x = spread ? 0 : DataInk.left(style.align, w, total);
        if (withGlyph) {
            glyph = glyph(glyphS);
            glyphX = x + glyphS / 2f;
            glyphY = top + rowH / 2f;
            x += glyphS + gap * 0.7f;
        }
        heroPaint = tp;
        hero = t;
        heroX = x;
        heroBase = DataInk.baseline(tp, top);
        x += tw;
        if (!cond.isEmpty()) {
            x += gap;
            addMeta(new DataInk.Run[] {new DataInk.Run(cond, label)}, x, heroBase);
        }
        if (withRange) {
            trailing = DataInk.runs(r, dim);
            trailingX = spread ? w - rw : x + (cond.isEmpty() ? 0 : DataInk.width(label, cond)) + gap * 1.5f;
        }
    }

    /** {@code large} and {@code glyph}: a hero temperature with meta lines beside or below. */
    private void layoutHero(float w, float h, boolean withGlyph) {
        TextPaint label = DataInk.text(style.font2, style.color);
        TextPaint dim = DataInk.text(style.font2, style.muted);
        float lh2 = DataInk.lineHeight(label) * Math.max(1f, style.font2.lineHeight);
        String c = style.font2.apply(condition(false));
        String r = hasRange() ? style.font2.apply(range()) : "";
        String p = style.font2.apply(placeName());
        String t = temp();

        float glyphS = withGlyph ? Math.min(h, w * 0.36f) : 0;
        float gapG = withGlyph ? Math.max(ctx.px(18), glyphS * 0.14f) : 0;
        float avail = w - glyphS - gapG;

        List<String> meta = new ArrayList<>();
        List<Paint> metaPaint = new ArrayList<>();
        if (!c.isEmpty()) { meta.add(c); metaPaint.add(label); }
        if (!r.isEmpty()) { meta.add(r); metaPaint.add(dim); }
        if (!p.isEmpty()) { meta.add(p); metaPaint.add(dim); }

        if (withGlyph) {
            // Glyph | temperature over its meta lines.
            int lines = meta.size();
            float minHero = style.font.sizePx * 1.3f;
            while (lines > 1 && h - lines * lh2 - ctx.px(8) < minHero) lines--;
            List<String> shown = new ArrayList<>(meta.subList(0, Math.min(lines, meta.size())));
            if (lines < meta.size() && !shown.isEmpty()) {
                // Merge what was dropped into the last line when it fits.
                String merged = String.join(DataInk.DOT, meta.subList(lines - 1, meta.size()));
                if (DataInk.width(label, merged) <= avail) shown.set(lines - 1, merged);
            }
            float metaH = shown.size() * lh2;
            float heroGap = shown.isEmpty() ? 0 : ctx.px(10);
            heroPaint = hero(t, h - metaH - heroGap, avail);
            Rect b = DataInk.inkBounds(heroPaint, t);
            float blockH = b.height() + heroGap + metaH;
            float top = DataInk.top(style.valign == Gravity.TOP ? Gravity.CENTER_VERTICAL : style.valign, h, blockH);
            float textW = Math.max(DataInk.width(heroPaint, t), maxWidth(shown, label, avail));
            float groupW = glyphS + gapG + textW;
            float x0 = DataInk.left(style.align, w, groupW);
            glyph = glyph(glyphS);
            glyphX = x0 + glyphS / 2f;
            glyphY = h / 2f;
            hero = t;
            heroX = x0 + glyphS + gapG - b.left;
            heroBase = top - b.top;
            float y = top + b.height() + heroGap;
            for (int i = 0; i < shown.size(); i++) {
                Paint mp = i == 0 && !c.isEmpty() ? label : dim;
                String s = DataInk.truncate(mp, shown.get(i), avail);
                addMeta(new DataInk.Run[] {new DataInk.Run(s, mp)}, x0 + glyphS + gapG, DataInk.baseline(mp, y));
                y += lh2;
            }
            return;
        }

        // large: temperature with a column to its side; stacks when the box is narrow.
        float colW = maxWidth(meta, label, w);
        float colH = meta.size() * lh2;
        float gap = ctx.px(22);
        heroPaint = hero(t, h, Math.max(1, w - colW - gap));
        Rect b = DataInk.inkBounds(heroPaint, t);
        float heroW = b.width();
        boolean side = heroW + gap + colW <= w && heroPaint.getTextSize() >= style.font.sizePx * 1.4f;
        if (!side) {
            heroPaint = hero(t, Math.max(style.font.sizePx, h - colH - ctx.px(10)), w);
            b = DataInk.inkBounds(heroPaint, t);
            heroW = b.width();
        }
        hero = t;
        if (side) {
            float groupW = heroW + gap + colW;
            float x0 = DataInk.left(style.align, w, groupW);
            float top = DataInk.top(style.valign, h, b.height());
            heroX = x0 - b.left;
            heroBase = top - b.top;
            // The column sits on the numerals' optical centre.
            float y = top + (b.height() - colH) / 2f;
            for (int i = 0; i < meta.size(); i++) {
                addMeta(new DataInk.Run[] {new DataInk.Run(meta.get(i), metaPaint.get(i))}, x0 + heroW + gap, DataInk.baseline(metaPaint.get(i), y));
                y += lh2;
            }
        } else {
            float blockH = b.height() + ctx.px(10) + colH;
            float top = DataInk.top(style.valign, h, blockH);
            heroX = DataInk.left(style.align, w, heroW) - b.left;
            heroBase = top - b.top;
            float y = top + b.height() + ctx.px(10);
            for (int i = 0; i < meta.size() && y + lh2 <= h + 1; i++) {
                String s = DataInk.truncate(metaPaint.get(i), meta.get(i), w);
                addMeta(new DataInk.Run[] {new DataInk.Run(s, metaPaint.get(i))}, DataInk.left(style.align, w, DataInk.width(metaPaint.get(i), s)),
                        DataInk.baseline(metaPaint.get(i), y));
                y += lh2;
            }
        }
    }

    /** Paint whose numerals fill {@code inkHeight} without exceeding {@code maxW}. */
    private TextPaint hero(String t, float inkHeight, float maxW) {
        TextPaint p = DataInk.text(style.font, style.color);
        Rect b = DataInk.inkBounds(p, t);
        if (b.height() <= 0) return p;
        float size = p.getTextSize() * inkHeight / b.height();
        size = Math.min(size, style.font.sizePx * 4.5f);
        size = Math.max(size, style.font.sizePx * 0.8f);
        p.setTextSize(size);
        float tw = DataInk.width(p, t);
        if (tw > maxW && tw > 0) p.setTextSize(Math.max(1, size * maxW / tw));
        return p;
    }

    private static float maxWidth(List<String> lines, Paint p, float cap) {
        float m = 0;
        for (String s : lines) m = Math.max(m, DataInk.width(p, s));
        return Math.min(m, cap);
    }

    private void addMeta(DataInk.Run[] runs, float x, float baseline) {
        metaLines.add(runs);
        metaPos.add(new float[] {x, baseline});
    }

    // ---- draw -----------------------------------------------------------------------------------

    @Override
    void draw(Canvas c, float w, float h) {
        if (lineRuns != null) {
            DataInk.drawRuns(c, lineRuns, lineX, lineY);
            return;
        }
        if (glyph != null) glyph.draw(c, glyphX, glyphY);
        if (heroPaint != null && hero != null) c.drawText(hero, heroX, heroBase, heroPaint);
        for (int i = 0; i < metaLines.size(); i++) {
            float[] pos = metaPos.get(i);
            float x = pos[0];
            for (DataInk.Run r : metaLines.get(i)) {
                c.drawText(r.text, x, pos[1], r.paint);
                x += r.paint.measureText(r.text);
            }
        }
        if (trailing != null) {
            float x = trailingX;
            for (DataInk.Run r : trailing) {
                c.drawText(r.text, x, heroBase, r.paint);
                x += r.paint.measureText(r.text);
            }
        }
    }
}
