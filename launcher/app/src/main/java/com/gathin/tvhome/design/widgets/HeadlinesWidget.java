package com.gathin.tvhome.design.widgets;

import android.graphics.Canvas;
import android.graphics.Paint;
import android.text.Layout;
import android.text.TextPaint;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.Style;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * {@code headlines}: a Hacker News list ({@code list}: top, best, new, ask, show) or an RSS/Atom feed. {@code list} sets numbered,
 * ruled stories (in two columns on wide boxes) with a "312 points · example.com" meta line;
 * {@code lead} shows one story large and rotates; {@code ticker} scrolls them past a label chip.
 */
final class HeadlinesWidget extends FeedWidget {

    private static final long CACHE_MS = 15 * 60_000L;

    private final String kind;
    private final String source;
    private final String feedUrl;
    private final String hnListName;
    private final int count;
    private final long rotateMs;
    private final Crossfade fade;

    private List<Feeds.Story> stories = new ArrayList<>();
    private int index;
    private List<Long> hnIds=new ArrayList<>();
    private final java.util.Map<Long,Feeds.Story> hnStories=new java.util.HashMap<>();
    private void acceptHn() {
        List<Feeds.Story> out=new ArrayList<>();for(long id:hnIds)if(hnStories.containsKey(id))out.add(hnStories.get(id));
        if(!out.isEmpty())accept(out);
    }
    private Crossfade.Painter current, previous;

    HeadlinesWidget(WidgetNode node, Style style, DesignContext ctx) {
        super(node, style, ctx, style.prop("style", "list"));
        kind = style.prop("style", "list");
        source = style.prop("source", "hackernews");
        feedUrl = style.prop("url", "").trim();
        hnListName = style.prop("list", "top");
        count = Math.max(1, Math.min(12, style.prop("count", 5)));
        rotateMs = Math.max(0, style.prop("rotateSeconds", 12)) * 1000L;
        fade = new Crossfade(view, 900);
    }

    @Override
    void onStart() {
        super.onStart();
        if ("rss".equals(source) && !feedUrl.startsWith("https://") && !feedUrl.startsWith("http://")) {
            noData();
            return;
        }
        every(CACHE_MS, this::fetch);
        // Relative times ("2 h ago") age with the clock.
        everyMinute(() -> {
            if (hasData && "rss".equals(source)) relayout();
        });
        if ("lead".equals(kind)) scheduleRotation();
    }

    @Override
    void onStop() {
        super.onStop();
        fade.end();
        previous = null;
    }

    private void fetch() {
        if ("rss".equals(source)) {
            String key = "rss-" + Integer.toHexString(feedUrl.hashCode());
            load(feedUrl, CACHE_MS, key, body -> {
                List<Feeds.Story> s = Feeds.parseFeed(body, count);
                return s.isEmpty() ? null : s;
            }, this::accept);
        } else {
            String hnList = Feeds.hnListUrl(hnListName);
            String listKey="hn-list-"+Integer.toHexString(hnList.hashCode());
            load(hnList,CACHE_MS,listKey,body->{
                List<Long> ids=Feeds.parseIds(body,count);return ids.isEmpty()?null:ids;
            },ids->{
                java.util.Set<String> keys=new java.util.HashSet<>();keys.add(listKey);
                for(long id:ids)keys.add("hn-item-"+id);retainLoads(keys);
                hnIds=ids;hnStories.keySet().retainAll(ids);acceptHn();
                for(long id:ids)load(Feeds.hnItemUrl(id),CACHE_MS,"hn-item-"+id,Feeds::parseHnItem,story->{
                    hnStories.put(id,story);acceptHn();
                });
            });
        }
    }

    private void accept(List<Feeds.Story> next) {
        stories = next;
        index = Math.min(index, next.size() - 1);
        previous = null;
        current = null;
        dataReady();
    }

    private void scheduleRotation() {
        if (rotateMs <= 0) return;
        later(rotateMs, () -> {
            if (hasData && stories.size() > 1 && view.isShown()) {
                previous = current;
                index = (index + 1) % stories.size();
                current = null;
                relayout();
                fade.start();
            }
            scheduleRotation();
        });
    }

    @Override
    void layout(float w, float h) {
        if (stories.isEmpty()) return;
        long now = System.currentTimeMillis();
        Locale loc = Locale.getDefault();
        if (tickerStyle) {
            TextPaint ink = DataInk.text(style.font, style.color);
            TextPaint meta = DataInk.text(style.font2, metaColor());
            List<List<DataInk.Run>> items = new ArrayList<>();
            for (Feeds.Story s : stories) {
                items.add(DataInk.runs(style.font.apply(s.title), ink, "   ", ink, style.font2.apply(s.source), meta));
            }
            layoutTicker(w, h, items);
            current = null;
        } else if ("lead".equals(kind)) {
            current = leadSlide(stories.get(index), w, h, now, loc);
        } else {
            current = listSlide(w, h, now, loc);
        }
    }

    private float eyebrowHeight(TextPaint p) {
        return label.isEmpty() ? 0 : DataInk.lineHeight(p) + ctx.px(12);
    }

    private Crossfade.Painter leadSlide(Feeds.Story s, float w, float h, long now, Locale loc) {
        TextPaint eyebrow = DataInk.text(style.font2, style.accent);
        TextPaint counter = DataInk.text(style.font2, style.muted);
        TextPaint meta = DataInk.text(style.font2, style.muted);
        List<DataInk.Run> brow = new ArrayList<>();
        if (!label.isEmpty()) brow.add(new DataInk.Run(style.font2.apply(label), eyebrow));
        if (stories.size() > 1) {
            String n = String.format(loc, "%02d / %02d", index + 1, stories.size());
            if (!brow.isEmpty()) brow.add(new DataInk.Run("   ", counter));
            brow.add(new DataInk.Run(n, counter));
        }
        float browH = brow.isEmpty() ? 0 : DataInk.lineHeight(eyebrow) + ctx.px(12);
        float metaH = DataInk.lineHeight(meta) + ctx.px(10);
        Layout.Alignment align = DataInk.alignment(style.align);
        DataInk.Block title = DataInk.block(style.font.apply(s.title), style.font, style.color, (int) w, h - browH - metaH, align, 0.72f, 1.25f, 0);
        String m = DataInk.truncate(meta, style.font2.apply(s.meta(now, loc)), w);
        float total = browH + title.height() + metaH;
        float top = DataInk.top(style.valign, h, total);
        float bx = DataInk.left(style.align, w, DataInk.width(brow));
        float mx = DataInk.left(style.align, w, DataInk.width(meta, m));
        return c -> {
            if (!brow.isEmpty()) DataInk.drawRuns(c, brow, bx, top);
            title.draw(c, 0, top + browH);
            c.drawText(m, mx, DataInk.baseline(meta, top + browH + title.height() + ctx.px(10)), meta);
        };
    }

    private Crossfade.Painter listSlide(float w, float h, long now, Locale loc) {
        TextPaint eyebrow = DataInk.text(style.font2, style.accent);
        TextPaint num = DataInk.text(style.font2, style.accent);
        TextPaint meta = DataInk.text(style.font2, style.muted);
        TextPaint ink = DataInk.text(style.font, style.color);
        Paint rule = DataInk.fill(DataInk.alpha(style.muted, 0.45f));
        float hair = Math.max(1f, ctx.px(1));
        float browH = eyebrowHeight(eyebrow);
        String brow = label.isEmpty() ? "" : style.font2.apply(label);

        int n = stories.size();
        int columns = w >= ctx.px(860) && n >= 4 ? 2 : 1;
        float colGap = ctx.px(40);
        float colW = (w - colGap * (columns - 1)) / columns;
        int rows = (int) Math.ceil(n / (double) columns);
        float numW = DataInk.width(num, "00") + ctx.px(14);
        float textW = colW - numW;
        float lineH = DataInk.lineHeight(ink) * style.font.lineHeight;
        float metaH = DataInk.lineHeight(meta);
        float padTop = ctx.px(10), metaGap = ctx.px(4);
        float avail = h - browH;
        // Fewer rows rather than cramped ones.
        while (rows > 1 && avail / rows < padTop + lineH + hair) rows--;
        float rowH = avail / rows;
        boolean withMeta = rowH >= padTop + lineH + metaGap + metaH + hair;
        int maxLines = Math.max(1, Math.min(3, (int) Math.floor((rowH - padTop - hair - (withMeta ? metaGap + metaH : 0)) / lineH)));
        int shown = Math.min(n, rows * columns);

        List<DataInk.Block> titles = new ArrayList<>();
        List<String> metas = new ArrayList<>();
        for (int i = 0; i < shown; i++) {
            Feeds.Story s = stories.get(i);
            TextPaint p = DataInk.text(style.font, style.color);
            titles.add(new DataInk.Block(DataInk.lines(style.font.apply(s.title), p, (int) textW, Layout.Alignment.ALIGN_NORMAL,
                    style.font.lineHeight, maxLines), p));
            metas.add(withMeta ? DataInk.truncate(meta, style.font2.apply(s.meta(now, loc)), textW) : null);
        }
        final int rowsF = rows;
        return c -> {
            if (!brow.isEmpty()) c.drawText(brow, 0, DataInk.baseline(eyebrow, 0), eyebrow);
            for (int i = 0; i < titles.size(); i++) {
                int col = i / rowsF, row = i % rowsF;
                float x = col * (colW + colGap);
                float y = browH + row * rowH;
                c.drawRect(x, y, x + colW, y + hair, rule);
                y += hair + padTop;
                DataInk.Block t = titles.get(i);
                c.drawText(String.format(loc, "%02d", i + 1), x, y + t.layout.getLineBaseline(0), num);
                t.draw(c, x + numW, y);
                String m = metas.get(i);
                if (m != null) c.drawText(m, x + numW, DataInk.baseline(meta, y + t.height() + metaGap), meta);
            }
        };
    }

    @Override
    void draw(Canvas c, float w, float h) {
        if (tickerStyle) {
            drawTicker(c, w, h);
            return;
        }
        if (current == null) return;
        fade.draw(c, w, h, ctx.px(12), previous, current);
        if (!fade.running()) previous = null;
    }
}
