package com.gathin.tvhome.design.widgets;

import android.graphics.Canvas;
import android.text.TextPaint;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.Style;

import java.util.List;

/**
 * Shared ticker plumbing for {@code headlines} and {@code quakes}: an optional label chip and a
 * continuously scrolling strip, both drawn directly; paused whenever the widget stops.
 */
abstract class FeedWidget extends DataWidget {

    /** Marquee speed in canvas units per second (≈75 px/s at 1080p). */
    static final double TICKER_SPEED = 75;

    final boolean tickerStyle;
    final String label;
    Ticker ticker;
    private Ticker.Chip chip;

    FeedWidget(WidgetNode node, Style style, DesignContext ctx, String kind) {
        super(node, style, ctx);
        tickerStyle = "ticker".equals(kind);
        label = style.prop("label", "");
        if (tickerStyle) {
            ticker = new Ticker(view, ctx.px(TICKER_SPEED), ctx.px(56), DataInk.alpha(style.color, 0.55f),
                    Math.max(2f, ctx.px(4)));
        }
    }

    /**
     * Secondary text color. On a filled panel without an explicit {@code muted}, the theme's
     * muted token was made for the page, not this fill, so derive it from the ink instead.
     */
    int metaColor() {
        if (style.background != 0 && !node.style().containsKey("muted")) return DataInk.alpha(style.color, 0.66f);
        return style.muted;
    }

    @Override
    void onStart() {
        if (ticker != null) {
            ticker.start();
            if (!ticker.animating()) every(6000, ticker::nextPage);
        }
    }

    @Override
    void onStop() {
        if (ticker != null) ticker.stop();
    }

    @Override
    void onDetached() {
        if (ticker != null) ticker.stop();
    }

    /** Lays out the chip and the strip's edge fade for a ticker of size w×h. */
    void layoutTicker(float w, float h, List<List<DataInk.Run>> items) {
        chip = null;
        float x0 = 0;
        if (!label.isEmpty()) {
            int fill, ink;
            if (style.background != 0) {
                fill = style.color;
                ink = style.background | 0xFF000000;
            } else {
                fill = style.accent;
                ink = Ticker.contrast(style.accent);
            }
            // A slanted plate fills the strip's height, like a broadcast crawl's source box.
            float lean = (float) Math.max(0, Math.min(0.6, style.prop("labelSlant", 0.0)));
            TextPaint lp = DataInk.text(style.font2, ink);
            float padY = lean > 0 ? Math.max(ctx.px(4), (h - DataInk.lineHeight(lp)) / 2f) : ctx.px(8);
            chip = new Ticker.Chip(style.font2.apply(label), style.font2, fill, ink, ctx.px(lean > 0 ? 18 : 14), padY, ctx.px(4), lean);
            x0 = chip.w + ctx.px(28);
        }
        tickerX = x0;
        tickerW = Math.max(0, w - x0);
        ticker.setItems(items);
        TextPaint first = items.isEmpty() ? DataInk.text(style.font, style.color) : (TextPaint) items.get(0).get(0).paint;
        tickerTop = (h - DataInk.lineHeight(first)) / 2f;
        ticker.setEdgeFade(style.background, ctx.px(40), tickerX, tickerX + tickerW);
    }

    private float tickerX, tickerW, tickerTop;

    void drawTicker(Canvas c, float w, float h) {
        if (chip != null) chip.draw(c, 0, h / 2f);
        ticker.draw(c, tickerX, tickerW, tickerTop, h);
    }
}
