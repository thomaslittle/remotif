package com.gathin.tvhome.design.widgets;

import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.Typeface;
import android.text.TextPaint;
import android.text.TextUtils;
import android.view.Gravity;

import com.gathin.tvhome.design.DesignContext;

/** Text paint and measuring helpers shared by the core widgets. */
final class Ink {
    private static final Rect BOUNDS = new Rect();

    private Ink() {}

    static TextPaint paint(DesignContext.Font font, int color) {
        return paint(font, font.sizePx, color);
    }

    static TextPaint paint(DesignContext.Font font, float sizePx, int color) {
        TextPaint p = new TextPaint(Paint.ANTI_ALIAS_FLAG | Paint.SUBPIXEL_TEXT_FLAG | Paint.LINEAR_TEXT_FLAG);
        p.setTypeface(font.typeface != null ? font.typeface : Typeface.DEFAULT);
        p.setTextSize(Math.max(1f, sizePx));
        p.setLetterSpacing(font.tracking);
        p.setColor(color);
        return p;
    }

    /** Same paint with tabular figures so ticking digits never shift. */
    static TextPaint figures(DesignContext.Font font, float sizePx, int color) {
        TextPaint p = paint(font, sizePx, color);
        p.setFontFeatureSettings("'tnum' 1, 'lnum' 1");
        return p;
    }

    /** Height of capital H above the baseline. */
    static float capHeight(Paint p) {
        return glyphTop(p, "H");
    }

    /** Height of the figure 0 above the baseline (lining figures). */
    static float figureHeight(Paint p) {
        return glyphTop(p, "0");
    }

    private static float glyphTop(Paint p, String s) {
        synchronized (BOUNDS) {
            p.getTextBounds(s, 0, s.length(), BOUNDS);
            float h = -BOUNDS.top;
            return h > 0 ? h : p.getTextSize() * 0.7f;
        }
    }

    /** Vertical center of a glyph relative to the baseline (negative is above). */
    static float glyphCenter(Paint p, String s) {
        synchronized (BOUNDS) {
            p.getTextBounds(s, 0, s.length(), BOUNDS);
            return (BOUNDS.top + BOUNDS.bottom) / 2f;
        }
    }

    /** Advance width without the trailing letter-spacing Android adds after the last glyph. */
    static float width(Paint p, String s) {
        if (s == null || s.isEmpty()) return 0;
        float w = p.measureText(s);
        return Math.max(0, w - p.getLetterSpacing() * p.getTextSize());
    }

    /**
     * Fits one line into {@code maxWidth}: shrinks the paint down to {@code minScale} of its size,
     * then ellipsizes. Returns the text to draw; the paint keeps the chosen size.
     */
    static String fitLine(TextPaint p, String text, float maxWidth, float minScale) {
        if (text == null) return "";
        if (maxWidth <= 0) return "";
        float size = p.getTextSize();
        float w = width(p, text);
        if (w <= maxWidth) return text;
        float scale = Math.max(minScale, maxWidth / w);
        p.setTextSize(size * scale);
        if (width(p, text) <= maxWidth + 0.5f) return text;
        return TextUtils.ellipsize(text, p, maxWidth, TextUtils.TruncateAt.END).toString();
    }

    /** Left x of a run of {@code w} inside [left, right] for a Style horizontal gravity. */
    static float alignX(int align, float left, float right, float w) {
        if (align == Gravity.CENTER_HORIZONTAL) return left + (right - left - w) / 2f;
        if (align == Gravity.END) return right - w;
        return left;
    }

    /** Top y of a block of {@code h} inside [top, bottom] for a Style vertical gravity. */
    static float alignY(int valign, float top, float bottom, float h) {
        if (valign == Gravity.CENTER_VERTICAL) return top + (bottom - top - h) / 2f;
        if (valign == Gravity.BOTTOM) return bottom - h;
        return top;
    }

    static Paint fill(int color) {
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        p.setColor(color);
        p.setStyle(Paint.Style.FILL);
        return p;
    }

    static Paint stroke(int color, float width) {
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        p.setColor(color);
        p.setStyle(Paint.Style.STROKE);
        p.setStrokeWidth(width);
        p.setStrokeCap(Paint.Cap.ROUND);
        return p;
    }
}
