package com.gathin.tvhome.design.widgets;

import android.graphics.Canvas;
import android.text.TextPaint;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.Style;

/**
 * {@code caption}: title and credit of an image source's current item. Hidden while the source
 * has no title; changes crossfade with the image.
 */
final class CaptionWidget extends DataWidget {

    private final String sourceId;
    private final boolean showCredit;
    private final Crossfade fade;
    private boolean subscribed;
    private String title = "", credit = "";
    private Crossfade.Painter current, previous;

    CaptionWidget(WidgetNode node, Style style, DesignContext ctx) {
        super(node, style, ctx);
        sourceId = style.prop("source", "");
        showCredit = style.prop("showCredit", true);
        fade = new Crossfade(view, 900);
    }

    @Override
    void onStart() {
        if (!hasData) setCollapsed(true);
        if (sourceId.isEmpty() || subscribed) return;
        subscribed = true;
        ctx.observeSource(sourceId, (bitmap, t, c) -> {
            String nt = Feeds.clean(t), nc = Feeds.creditLine(c);
            if (nt.equals(title) && nc.equals(credit)) return;
            title = nt;
            credit = nc;
            if (title.isEmpty()) {
                noData();
                current = previous = null;
                return;
            }
            previous = hasData && started ? current : null;
            current = null;
            dataReady();
            if (previous != null) fade.start();
        });
    }

    @Override
    void onStop() {
        fade.end();
        previous = null;
    }

    @Override
    void layout(float w, float h) {
        if (title.isEmpty()) return;
        TextPaint meta = DataInk.text(style.font2, style.muted);
        String cr = showCredit && !credit.isEmpty() ? DataInk.truncate(meta, style.font2.apply(credit), w) : "";
        float creditH = cr.isEmpty() ? 0 : DataInk.lineHeight(meta) + ctx.px(8);
        DataInk.Block block = DataInk.block(style.font.apply(title), style.font, style.color, (int) w, h - creditH,
                DataInk.alignment(style.align), 0.8f, 0);
        float total = block.height() + creditH;
        float top = DataInk.top(style.valign, h, total);
        float cx = DataInk.left(style.align, w, DataInk.width(meta, cr));
        // The credit never leaves the box, even when a one-line title is taller than its share.
        float creditTop = Math.min(top + block.height() + ctx.px(8), h - DataInk.lineHeight(meta));
        float titleTop = Math.max(0, Math.min(top, creditTop - ctx.px(4) - block.height()));
        current = c -> {
            block.draw(c, 0, cr.isEmpty() ? top : titleTop);
            if (!cr.isEmpty()) c.drawText(cr, cx, DataInk.baseline(meta, creditTop), meta);
        };
    }

    @Override
    void draw(Canvas c, float w, float h) {
        if (current == null) return;
        fade.draw(c, w, h, ctx.px(6), previous, current);
        if (!fade.running()) previous = null;
    }
}
