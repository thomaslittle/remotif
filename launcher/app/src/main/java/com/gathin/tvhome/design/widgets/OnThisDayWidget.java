package com.gathin.tvhome.design.widgets;

import android.graphics.Canvas;
import android.graphics.Paint;
import android.text.Layout;
import android.text.TextPaint;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.Style;

import java.time.LocalDate;
import java.util.ArrayList;
import java.util.List;

/**
 * {@code onthisday}: Wikipedia's selected anniversaries for today. {@code lead} sets one event
 * large under an "ON THIS DAY · 1969" eyebrow and rotates with a crossfade; {@code list} shows
 * as many dated events as fit, ruled, paging when there are more.
 */
final class OnThisDayWidget extends DataWidget {

    private static final long CACHE_MS = 6 * 3_600_000L;

    private final boolean lead;
    private final int count;
    private final long rotateMs;
    private final boolean showYear;
    private final Crossfade fade;

    private List<Feeds.Event> events = new ArrayList<>();
    private LocalDate loadedFor;
    private int index;
    private int perPage = 1;
    private Crossfade.Painter current, previous;

    OnThisDayWidget(WidgetNode node, Style style, DesignContext ctx) {
        super(node, style, ctx);
        lead = !"list".equals(style.prop("style", "lead"));
        count = Math.max(1, Math.min(20, style.prop("count", 5)));
        rotateMs = Math.max(0, style.prop("rotateSeconds", 20)) * 1000L;
        showYear = style.prop("showYear", true);
        fade = new Crossfade(view, 900);
    }

    @Override
    void onStart() {
        every(CACHE_MS, this::fetch);
        everyMinute(() -> {
            if (!LocalDate.now().equals(loadedFor)) fetch();
        });
        scheduleRotation();
    }

    @Override
    void onStop() {
        fade.end();
        previous = null;
    }

    private void fetch() {
        LocalDate today = LocalDate.now();
        String url = Feeds.onThisDayUrl(today.getMonthValue(), today.getDayOfMonth());
        String key = String.format(java.util.Locale.ROOT, "onthisday-%02d%02d", today.getMonthValue(), today.getDayOfMonth());
        retainLoads(java.util.Set.of(key));
        load(url, CACHE_MS, key, body -> {
            List<Feeds.Event> picked = Feeds.pickEvents(Feeds.parseOnThisDay(body), count);
            return picked.isEmpty() ? null : picked;
        }, picked -> {
            loadedFor = today;
            events = picked;
            index = 0;
            previous = null;
            current = null;
            dataReady();
        });
    }

    private void scheduleRotation() {
        if (rotateMs <= 0) return;
        later(rotateMs, () -> {
            int pages = lead ? events.size() : (int) Math.ceil(events.size() / (double) Math.max(1, perPage));
            if (hasData && pages > 1 && view.isShown()) {
                previous = current;
                index = (index + (lead ? 1 : perPage)) % (lead ? events.size() : pages * perPage);
                if (!lead && index >= events.size()) index = 0;
                current = null;
                relayout();
                fade.start();
            }
            scheduleRotation();
        });
    }

    @Override
    void layout(float w, float h) {
        if (events.isEmpty()) return;
        current = lead ? leadSlide(events.get(index % events.size()), w, h) : listSlide(w, h);
    }

    private Crossfade.Painter leadSlide(Feeds.Event e, float w, float h) {
        TextPaint label = DataInk.text(style.font2, style.muted);
        TextPaint year = DataInk.text(style.font2, style.accent);
        String eyebrowText = style.font2.apply("On this day");
        List<DataInk.Run> eyebrow = showYear
                ? DataInk.runs(eyebrowText, label, DataInk.DOT, label, yearText(e.year), year)
                : DataInk.runs(eyebrowText, label);
        float eyebrowH = DataInk.lineHeight(label);
        float gap = Math.max(ctx.px(10), style.font.sizePx * 0.32f);
        float textH = h - eyebrowH - gap;
        Layout.Alignment align = DataInk.alignment(style.align);
        DataInk.Block block = DataInk.block(e.text, style.font, style.color, (int) w, textH, align, 0.74f, 1.3f, 0);
        float total = eyebrowH + gap + block.height();
        float top = DataInk.top(style.valign, h, total);
        float ex = DataInk.left(style.align, w, DataInk.width(eyebrow));
        Paint rule = DataInk.fill(style.accent);
        float ruleW = ctx.px(28), ruleH = Math.max(1f, ctx.px(2));
        boolean drawRule = style.align == android.view.Gravity.START;
        return c -> {
            float x = ex;
            if (drawRule) {
                // A short accent rule leads the eyebrow, like a section mark.
                float cy = DataInk.baseline(label, top) - DataInk.capHeight(label) / 2f;
                c.drawRect(0, cy - ruleH / 2, ruleW, cy + ruleH / 2, rule);
                x += ruleW + ctx.px(12);
            }
            DataInk.drawRuns(c, eyebrow, x, top);
            block.draw(c, 0, top + eyebrowH + gap);
        };
    }

    /** "1969", or "44 BC" for negative years. */
    private static String yearText(int y) {
        return y < 0 ? (-y) + " BC" : Integer.toString(y);
    }

    private Crossfade.Painter listSlide(float w, float h) {
        TextPaint year = DataInk.text(style.font2, style.accent);
        TextPaint ink = DataInk.text(style.font, style.color);
        Paint rule = DataInk.fill(DataInk.alpha(style.muted, 0.5f));
        float yearW = showYear ? DataInk.width(year, "0000") + ctx.px(18) : 0;
        float lineH = DataInk.lineHeight(ink) * style.font.lineHeight;
        float pad = ctx.px(12);
        float hair = Math.max(1f, ctx.px(1));
        List<DataInk.Block> blocks = new ArrayList<>();
        List<Feeds.Event> shown = new ArrayList<>();
        float y = 0;
        int start = index % Math.max(1, events.size());
        for (int i = start; i < events.size(); i++) {
            Feeds.Event e = events.get(i);
            float room = h - y - (shown.isEmpty() ? 0 : pad * 2 + hair);
            if (room < lineH) break;
            int maxLines = Math.max(1, Math.min(2, (int) Math.floor(room / lineH)));
            TextPaint p = DataInk.text(style.font, style.color);
            DataInk.Block b = new DataInk.Block(DataInk.lines(e.text, p, (int) (w - yearW), Layout.Alignment.ALIGN_NORMAL,
                    style.font.lineHeight, maxLines), p);
            if (b.height() > room + 1) break;
            blocks.add(b);
            shown.add(e);
            y += (shown.size() > 1 ? pad * 2 + hair : 0) + b.height();
        }
        perPage = Math.max(1, shown.size());
        return c -> {
            float yy = 0;
            for (int i = 0; i < blocks.size(); i++) {
                if (i > 0) {
                    yy += pad;
                    c.drawRect(0, yy, w, yy + hair, rule);
                    yy += hair + pad;
                }
                DataInk.Block b = blocks.get(i);
                // Year sits on the first line's baseline.
                float base = yy + b.layout.getLineBaseline(0);
                if (showYear) c.drawText(yearText(shown.get(i).year), 0, base, year);
                b.draw(c, yearW, yy);
                yy += b.height();
            }
        };
    }

    @Override
    void draw(Canvas c, float w, float h) {
        if (current == null) return;
        fade.draw(c, w, h, ctx.px(12), previous, current);
        if (!fade.running()) previous = null;
    }
}
