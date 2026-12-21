package com.gathin.tvhome.design.widgets;

import android.annotation.SuppressLint;
import android.content.Context;
import android.graphics.Canvas;
import android.text.Layout;
import android.text.StaticLayout;
import android.text.TextPaint;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;

import java.util.ArrayList;
import java.util.List;

/**
 * Stacked runs of wrapped text (e.g. a quote and its attribution) aligned inside the view.
 * Text that would overflow is shrunk a little at a time (to about 70 %) before the last allowed line
 * ellipsizes, so nothing is clipped — descenders of the last line are always inside the view.
 */
final class TextBlockView extends View {
    static final class Run {
        final String text;
        final TextPaint paint;
        final float lineHeight;
        final int maxLines;
        /** Space above this run in px (ignored for the first visible run). */
        final float gapBefore;

        Run(String text, TextPaint paint, float lineHeight, int maxLines, float gapBefore) {
            this.text = text == null ? "" : text;
            this.paint = paint;
            this.lineHeight = lineHeight <= 0 ? 1.15f : lineHeight;
            this.maxLines = maxLines;
            this.gapBefore = gapBefore;
        }
    }

    private final int align;
    private final int valign;
    private final List<Run> runs = new ArrayList<>();
    private final List<StaticLayout> layouts = new ArrayList<>();
    private final List<Float> offsets = new ArrayList<>();
    private final List<Float> inkTops = new ArrayList<>();
    private float blockHeight;
    private boolean dirty = true;

    TextBlockView(Context context, int align, int valign) {
        super(context);
        this.align = align;
        this.valign = valign;
    }

    void setRuns(List<Run> next) {
        if (sameAs(next)) return;
        runs.clear();
        runs.addAll(next);
        dirty = true;
        StringBuilder description = new StringBuilder();
        for (Run r : runs) {
            if (r.text.isEmpty()) continue;
            if (description.length() > 0) description.append('\n');
            description.append(r.text);
        }
        setContentDescription(description);
        invalidate();
    }

    private boolean sameAs(List<Run> next) {
        if (next.size() != runs.size()) return false;
        for (int i = 0; i < next.size(); i++) {
            if (!next.get(i).text.equals(runs.get(i).text)) return false;
        }
        return !runs.isEmpty();
    }

    @Override
    protected void onSizeChanged(int w, int h, int oldw, int oldh) {
        dirty = true;
    }

    private void build() {
        dirty = false;
        layouts.clear();
        offsets.clear();
        int w = getWidth(), h = getHeight();
        if (w <= 0 || h <= 0) return;
        // Never break inside a word: start no larger than the longest word allows.
        float scale = 1f;
        for (Run r : runs) {
            float longest = 0;
            if (r.maxLines == 1) {
                // A one-line run shrinks (to 70 %) to fit before it ellipsizes.
                longest = Ink.width(r.paint, r.text);
                if (longest > w) scale = Math.min(scale, Math.max(0.7f, w / longest));
                continue;
            }
            for (String word : r.text.split("\\s+")) longest = Math.max(longest, Ink.width(r.paint, word));
            if (longest > w) scale = Math.min(scale, w / longest);
        }
        scale = Math.max(0.4f, scale);
        boolean bounded = false;
        while (true) {
            layouts.clear();
            offsets.clear();
            inkTops.clear();
            float y = 0;
            boolean first = true;
            for (Run r : runs) {
                if (r.text.isEmpty()) continue;
                TextPaint p = new TextPaint(r.paint);
                p.setTextSize(r.paint.getTextSize() * scale);
                StaticLayout layout = layout(r, p, w, bounded);
                if (!first) y += r.gapBefore * scale;
                float[] ink = inkExtent(layout);
                offsets.add(y);
                inkTops.add(ink[0]);
                layouts.add(layout);
                y += ink[1] - ink[0];
                first = false;
            }
            blockHeight = y;
            if (blockHeight <= h || bounded) break;
            // Shrink a little at a time; past 70 % keep the size and ellipsize the overflow.
            if (scale > 0.7f) scale *= 0.94f;
            else bounded = true;
        }
    }

    // Layout.BREAK_STRATEGY_* equal LineBreaker's constants; lint only knows the API 29 names.
    @SuppressLint("WrongConstant")
    private StaticLayout layout(Run r, TextPaint p, int w, boolean bounded) {
        Layout.Alignment a = align == Gravity.CENTER_HORIZONTAL ? Layout.Alignment.ALIGN_CENTER
                : align == Gravity.END ? Layout.Alignment.ALIGN_OPPOSITE : Layout.Alignment.ALIGN_NORMAL;
        StaticLayout.Builder b = StaticLayout.Builder.obtain(r.text, 0, r.text.length(), p, w)
                .setAlignment(a)
                .setLineSpacing(0f, r.lineHeight)
                .setIncludePad(false)
                .setBreakStrategy(Layout.BREAK_STRATEGY_HIGH_QUALITY)
                .setHyphenationFrequency(Layout.HYPHENATION_FREQUENCY_NONE);
        int maxLines = r.maxLines > 0 ? r.maxLines : Integer.MAX_VALUE;
        // Bound the lines to the view so a long run ellipsizes instead of running off the panel.
        float line = p.getFontMetrics().descent - p.getFontMetrics().ascent;
        int fits = Math.max(1, (int) Math.floor((getHeight() + 0.5f) / Math.max(1f, line * r.lineHeight)));
        if (bounded) maxLines = Math.min(maxLines, Math.max(1, fits));
        b.setMaxLines(maxLines).setEllipsize(TextUtils.TruncateAt.END);
        return b.build();
    }

    /**
     * Ink extent of a layout relative to its own top: from the cap height (or taller ascenders)
     * of the first line to the lowest descender of the last line.
     */
    private static float[] inkExtent(StaticLayout layout) {
        int last = layout.getLineCount() - 1;
        if (last < 0) return new float[] {0, 0};
        TextPaint p = layout.getPaint();
        android.graphics.Rect r = new android.graphics.Rect();
        CharSequence text = layout.getText();
        int s0 = layout.getLineStart(0), e0 = Math.max(s0, layout.getLineVisibleEnd(0));
        p.getTextBounds(text.toString(), s0, e0, r);
        float top = layout.getLineBaseline(0) - Math.max(Ink.capHeight(p), -r.top);
        int sl = layout.getLineStart(last), el = Math.max(sl, layout.getLineVisibleEnd(last));
        p.getTextBounds(text.toString(), sl, el, r);
        // Ellipsized lines draw a different string; keep a font descent of room for them.
        float descent = layout.getEllipsisCount(last) > 0 ? p.getFontMetrics().descent : Math.max(0, r.bottom);
        float bottom = layout.getLineBaseline(last) + descent;
        return new float[] {top, bottom};
    }

    /**
     * A top-aligned rect shorter than two lines is a single line's box: its ink is centered in it,
     * so labels line up with centered pills and rules drawn at the same y.
     */
    private int effectiveValign() {
        if (valign != Gravity.TOP || runs.isEmpty()) return valign;
        Run first = runs.get(0);
        float line = first.paint.getTextSize() * Math.max(1f, first.lineHeight);
        return getHeight() < 2 * line ? Gravity.CENTER_VERTICAL : valign;
    }

    @Override
    protected void onDraw(Canvas canvas) {
        if (dirty) build();
        if (layouts.isEmpty()) return;
        float top = Ink.alignY(effectiveValign(), 0, getHeight(), blockHeight);
        for (int i = 0; i < layouts.size(); i++) {
            canvas.save();
            canvas.translate(0, top + offsets.get(i) - inkTops.get(i));
            layouts.get(i).draw(canvas);
            canvas.restore();
        }
    }
}
