package com.gathin.tvhome.design.widgets;

import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.text.Layout;
import android.text.StaticLayout;
import android.text.TextPaint;
import android.text.TextUtils;
import android.view.Gravity;

import com.gathin.tvhome.design.DesignContext;

/**
 * Typography and paint helpers shared by the data widgets: FontSpec → TextPaint, single-line
 * fitting with graceful fallbacks, word-boundary truncation and multi-line blocks that shrink
 * a little before they truncate.
 */
final class DataInk {
    private DataInk() {}

    static final String DOT = " · ";
    static final String ELLIPSIS = "…";

    static TextPaint text(DesignContext.Font font, int color) {
        return text(font, font.sizePx, color);
    }

    static TextPaint text(DesignContext.Font font, float sizePx, int color) {
        TextPaint p = new TextPaint(Paint.ANTI_ALIAS_FLAG | Paint.SUBPIXEL_TEXT_FLAG | Paint.LINEAR_TEXT_FLAG);
        p.setTypeface(font.typeface);
        p.setTextSize(Math.max(1f, sizePx));
        p.setLetterSpacing(font.tracking);
        p.setColor(color);
        return p;
    }

    static Paint fill(int color) {
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        p.setStyle(Paint.Style.FILL);
        p.setColor(color);
        return p;
    }

    static Paint stroke(int color, float width) {
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        p.setStyle(Paint.Style.STROKE);
        p.setStrokeWidth(width);
        p.setStrokeCap(Paint.Cap.ROUND);
        p.setStrokeJoin(Paint.Join.ROUND);
        p.setColor(color);
        return p;
    }

    static int alpha(int color, float factor) {
        int a = Math.round(Color.alpha(color) * Math.max(0, Math.min(1, factor)));
        return (color & 0x00FFFFFF) | (a << 24);
    }

    /** Height of one line of text (ascent to descent) without extra leading. */
    static float lineHeight(Paint p) {
        Paint.FontMetrics fm = p.getFontMetrics();
        return fm.descent - fm.ascent;
    }

    /** Cap height approximation, for optically centring glyphs against text. */
    static float capHeight(Paint p) {
        return -p.getFontMetrics().ascent * 0.72f;
    }

    /** Baseline for a line whose box starts at {@code top}. */
    static float baseline(Paint p, float top) {
        return top - p.getFontMetrics().ascent;
    }

    /** Width without the trailing half of the last glyph's letter-spacing. */
    static float width(Paint p, String s) {
        if (s == null || s.isEmpty()) return 0;
        float w = p.measureText(s);
        return w - p.getLetterSpacing() * p.getTextSize() * 0.5f;
    }

    static float left(int align, float boxW, float contentW) {
        if (align == Gravity.CENTER_HORIZONTAL) return (boxW - contentW) / 2f;
        if (align == Gravity.END) return boxW - contentW;
        return 0;
    }

    static float top(int valign, float boxH, float contentH) {
        if (valign == Gravity.CENTER_VERTICAL) return (boxH - contentH) / 2f;
        if (valign == Gravity.BOTTOM) return boxH - contentH;
        return 0;
    }

    static Layout.Alignment alignment(int align) {
        if (align == Gravity.CENTER_HORIZONTAL) return Layout.Alignment.ALIGN_CENTER;
        if (align == Gravity.END) return Layout.Alignment.ALIGN_OPPOSITE;
        return Layout.Alignment.ALIGN_NORMAL;
    }

    /** First candidate that fits {@code maxW}; otherwise the last one truncated at a word. */
    static String fit(Paint p, float maxW, String... candidates) {
        String last = "";
        for (String c : candidates) {
            if (c == null || c.isEmpty()) continue;
            last = c;
            if (width(p, c) <= maxW) return c;
        }
        return truncate(p, last, maxW);
    }

    /** Truncates at a word boundary with an ellipsis; a single long word is cut by character. */
    static String truncate(Paint p, String s, float maxW) {
        if (s == null || s.isEmpty() || width(p, s) <= maxW) return s == null ? "" : s;
        String t = s;
        while (true) {
            int cut = t.lastIndexOf(' ');
            if (cut <= 0) break;
            t = stripTrailingPunctuation(t.substring(0, cut));
            if (width(p, t + ELLIPSIS) <= maxW) return t + ELLIPSIS;
        }
        TextPaint tp = p instanceof TextPaint ? (TextPaint) p : new TextPaint(p);
        return TextUtils.ellipsize(s, tp, Math.max(0, maxW), TextUtils.TruncateAt.END).toString();
    }

    private static String stripTrailingPunctuation(String s) {
        int end = s.length();
        while (end > 0 && ",;:·—–-".indexOf(s.charAt(end - 1)) >= 0 || end > 0 && s.charAt(end - 1) == ' ') end--;
        return s.substring(0, end);
    }

    static StaticLayout layout(CharSequence text, TextPaint p, int width, Layout.Alignment align, float lineMult) {
        return StaticLayout.Builder.obtain(text, 0, text.length(), p, Math.max(1, width))
                .setAlignment(align)
                .setLineSpacing(0, lineMult)
                .setIncludePad(false)
                .setBreakStrategy(Layout.BREAK_STRATEGY_HIGH_QUALITY)
                .setHyphenationFrequency(Layout.HYPHENATION_FREQUENCY_NONE)
                .build();
    }

    /**
     * Lays out {@code text} in at most {@code maxLines}; when it would overflow, the text is cut
     * at a word boundary and closed with an ellipsis on the last line.
     */
    static StaticLayout lines(String text, TextPaint p, int width, Layout.Alignment align, float lineMult, int maxLines) {
        StaticLayout l = layout(text, p, width, align, lineMult);
        if (maxLines <= 0 || l.getLineCount() <= maxLines) return l;
        // Find the cut with greedy breaking: optimal breaking shortens early lines.
        StaticLayout greedy = StaticLayout.Builder.obtain(text, 0, text.length(), p, Math.max(1, width))
                .setAlignment(align).setLineSpacing(0, lineMult).setIncludePad(false)
                .setBreakStrategy(Layout.BREAK_STRATEGY_SIMPLE)
                .setHyphenationFrequency(Layout.HYPHENATION_FREQUENCY_NONE).build();
        int end = greedy.getLineEnd(Math.min(maxLines, greedy.getLineCount()) - 1);
        String t = text.substring(0, end).trim();
        // Words that fit, closed with an ellipsis; drop one word at a time until the ellipsis fits.
        while (true) {
            String candidate = stripTrailingPunctuation(t) + ELLIPSIS;
            StaticLayout c = StaticLayout.Builder.obtain(candidate, 0, candidate.length(), p, Math.max(1, width))
                    .setAlignment(align).setLineSpacing(0, lineMult).setIncludePad(false)
                    .setBreakStrategy(Layout.BREAK_STRATEGY_SIMPLE)
                    .setHyphenationFrequency(Layout.HYPHENATION_FREQUENCY_NONE).build();
            if (c.getLineCount() <= maxLines) return c;
            int cut = t.lastIndexOf(' ');
            if (cut <= 0) return layout(TextUtils.ellipsize(text, p, width * maxLines * 0.95f,
                    TextUtils.TruncateAt.END).toString(), p, width, align, lineMult);
            t = t.substring(0, cut);
        }
    }

    /** A laid-out block with the paint it was laid out with. */
    static final class Block {
        final StaticLayout layout;
        final TextPaint paint;

        Block(StaticLayout layout, TextPaint paint) {
            this.layout = layout;
            this.paint = paint;
        }

        float height() {
            return layout.getHeight();
        }

        void draw(Canvas c, float x, float y) {
            c.save();
            c.translate(x, y);
            layout.draw(c);
            c.restore();
        }
    }

    /**
     * Fits text into a box: tries the font size, then steps down to {@code minScale} of it, and
     * finally truncates to the lines that fit at the smallest size. Balanced line breaks.
     */
    static Block block(String text, DesignContext.Font font, int color, int width, float height,
                       Layout.Alignment align, float minScale, int maxLines) {
        return block(text, font, color, width, height, align, minScale, 1f, maxLines);
    }

    /**
     * As {@link #block(String, DesignContext.Font, int, int, float, Layout.Alignment, float, int)},
     * but first tries growing up to {@code maxScale} so short text fills a generous box.
     */
    static Block block(String text, DesignContext.Font font, int color, int width, float height,
                       Layout.Alignment align, float minScale, float maxScale, int maxLines) {
        if (maxScale > 1f) {
            TextPaint g = text(font, font.sizePx, color);
            for (float s = maxScale; s > 1.001f; s -= 0.05f) {
                g.setTextSize(font.sizePx * s);
                StaticLayout l = balanced(text, g, width, align, font.lineHeight);
                if ((maxLines <= 0 || l.getLineCount() <= maxLines) && l.getHeight() <= height) return new Block(l, g);
            }
        }
        float size = font.sizePx;
        float min = size * minScale;
        TextPaint p = text(font, size, color);
        while (true) {
            p.setTextSize(size);
            StaticLayout l = balanced(text, p, width, align, font.lineHeight);
            boolean linesOk = maxLines <= 0 || l.getLineCount() <= maxLines;
            if (linesOk && l.getHeight() <= height) return new Block(l, p);
            if (size <= min) break;
            size = Math.max(min, size * 0.94f);
        }
        float lineH = lineHeight(p) * font.lineHeight;
        int fitLines = Math.max(1, (int) Math.floor((height + lineH - lineHeight(p)) / lineH));
        if (maxLines > 0) fitLines = Math.min(fitLines, maxLines);
        return new Block(lines(text, p, width, align, font.lineHeight, fitLines), p);
    }

    /** Balanced breaks avoid a lonely last word in display text. */
    static StaticLayout balanced(String text, TextPaint p, int width, Layout.Alignment align, float lineMult) {
        return StaticLayout.Builder.obtain(text, 0, text.length(), p, Math.max(1, width))
                .setAlignment(align)
                .setLineSpacing(0, lineMult)
                .setIncludePad(false)
                .setBreakStrategy(Layout.BREAK_STRATEGY_BALANCED)
                .setHyphenationFrequency(Layout.HYPHENATION_FREQUENCY_NONE)
                .build();
    }

    /** Draws one line whose box starts at {@code top}; returns the line height. */
    static float line(Canvas c, String s, Paint p, float x, float top) {
        c.drawText(s, x, baseline(p, top), p);
        return lineHeight(p);
    }

    // ---- runs: one line of differently styled pieces ----------------------------------------

    /** A piece of a line in its own paint (e.g. value in ink, separator in muted). */
    static final class Run {
        final String text;
        final Paint paint;

        Run(String text, Paint paint) {
            this.text = text;
            this.paint = paint;
        }
    }

    static java.util.List<Run> runs(Object... textThenPaint) {
        java.util.List<Run> out = new java.util.ArrayList<>();
        for (int i = 0; i + 1 < textThenPaint.length; i += 2) {
            String t = (String) textThenPaint[i];
            if (t != null && !t.isEmpty()) out.add(new Run(t, (Paint) textThenPaint[i + 1]));
        }
        return out;
    }

    static float width(java.util.List<Run> runs) {
        float w = 0;
        for (Run r : runs) w += r.paint.measureText(r.text);
        if (!runs.isEmpty()) {
            Paint last = runs.get(runs.size() - 1).paint;
            w -= last.getLetterSpacing() * last.getTextSize() * 0.5f;
        }
        return w;
    }

    /** Tallest line among the runs' paints. */
    static float height(java.util.List<Run> runs) {
        float h = 0;
        for (Run r : runs) h = Math.max(h, lineHeight(r.paint));
        return h;
    }

    /** First run list that fits; otherwise the last one with its final run truncated. */
    @SafeVarargs
    static java.util.List<Run> fitRuns(float maxW, java.util.List<Run>... candidates) {
        java.util.List<Run> last = null;
        for (java.util.List<Run> c : candidates) {
            if (c == null || c.isEmpty()) continue;
            last = c;
            if (width(c) <= maxW) return c;
        }
        if (last == null) return new java.util.ArrayList<>();
        java.util.List<Run> out = new java.util.ArrayList<>(last);
        Run tail = out.remove(out.size() - 1);
        float room = maxW - width(out) - (out.isEmpty() ? 0 : 0);
        String t = truncate(tail.paint, tail.text, Math.max(0, room));
        if (!t.isEmpty() && !t.equals(ELLIPSIS)) out.add(new Run(t, tail.paint));
        return out;
    }

    /**
     * Draws runs on one shared baseline: the runs are vertically aligned on the baseline of the
     * tallest paint, whose line box starts at {@code top}.
     */
    static void drawRuns(Canvas c, java.util.List<Run> runs, float x, float top) {
        float base = 0;
        for (Run r : runs) base = Math.max(base, -r.paint.getFontMetrics().ascent);
        for (Run r : runs) {
            c.drawText(r.text, x, top + base, r.paint);
            x += r.paint.measureText(r.text);
        }
    }

    /** Rounded "69°" bounds for big numerals: tight ink box rather than font line box. */
    static android.graphics.Rect inkBounds(Paint p, String s) {
        android.graphics.Rect r = new android.graphics.Rect();
        p.getTextBounds(s, 0, s.length(), r);
        return r;
    }
}
