package com.gathin.tvhome.design.widgets;

import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.RectF;
import android.text.TextPaint;
import android.view.Gravity;
import android.view.View;
import android.view.animation.LinearInterpolator;

import com.gathin.tvhome.design.Style;

/**
 * Split-flap clock: one card per digit (HH:MM[:SS]) with a hinge, separate top and bottom halves
 * and a real two-phase flip. When a digit changes, the old top half folds down toward the viewer
 * (projected with perspective and shaded as it turns), then the new bottom half falls the rest of
 * the way and settles with a small bounce.
 */
final class FlipClockView extends View {
    private static final long FLIP_MS = 520;
    private static final long STAGGER_MS = 70;

    private static final class Card {
        char now = ' ';
        char prev = ' ';
        float t = 1f;
        ValueAnimator anim;
        float x;
    }

    private final Style style;
    private final boolean showMeridiem;
    private final Card[] cards;
    private final int groups;

    private boolean pm;
    private String am = "AM", pmText = "PM";
    private String date;

    private float cardW, cardH, gap, colonW, merW, top, left, radius, band;
    private boolean geometry;

    private final TextPaint digits;
    private final TextPaint merOn, merOff, datePaint;
    private final Paint topFill, bottomFill, hinge, hingeLight, shade, colon;
    private final RectF rect = new RectF();
    private final Matrix matrix = new Matrix();
    private final float[] src = new float[8], dst = new float[8];
    private float baselineOffset;

    FlipClockView(Context context, Style style, boolean seconds, boolean meridiem) {
        super(context);
        this.style = style;
        this.showMeridiem = meridiem;
        groups = seconds ? 3 : 2;
        cards = new Card[groups * 2];
        for (int i = 0; i < cards.length; i++) cards[i] = new Card();
        int base = style.background != 0
                ? Colors.lift(style.background | 0xFF000000, 0.07f)
                : Colors.withAlpha(style.color, 0x24);
        topFill = Ink.fill(Colors.lift(base, 0.035f));
        bottomFill = Ink.fill(base);
        hinge = Ink.fill(0x99000000);
        hingeLight = Ink.fill(Colors.withAlpha(0xFFFFFFFF, 0x10));
        shade = Ink.fill(0xFF000000);
        colon = Ink.fill(style.color);
        digits = Ink.figures(style.font, style.font.sizePx, style.color);
        digits.setTextAlign(Paint.Align.CENTER);
        merOn = Ink.paint(style.font2, style.color);
        merOff = Ink.paint(style.font2, style.muted);
        datePaint = Ink.paint(style.font2, style.muted);
        setLayerType(LAYER_TYPE_NONE, null);
    }

    void setMeridiemLabels(String am, String pm) {
        this.am = style.font2.apply(am);
        this.pmText = style.font2.apply(pm);
        geometry = false;
    }

    void setDate(String date) {
        if (date != null && date.equals(this.date)) return;
        boolean had = this.date != null;
        this.date = date;
        if (had != (date != null)) geometry = false;
        invalidate();
    }

    /** {@code text} has one char per card (' ' for a blank card). */
    void show(String text, boolean afternoon, boolean animate) {
        if (pm != afternoon) {
            pm = afternoon;
            invalidate();
        }
        int order = 0;
        for (int i = cards.length - 1; i >= 0; i--) {
            Card card = cards[i];
            char c = i < text.length() ? text.charAt(i) : ' ';
            if (c == card.now) continue;
            if (card.anim != null) card.anim.end();
            if (!animate || !isAttachedToWindow() || !geometry) {
                card.prev = card.now = c;
                card.t = 1f;
                continue;
            }
            card.prev = card.now;
            card.now = c;
            card.t = 0f;
            ValueAnimator a = ValueAnimator.ofFloat(0f, 1f);
            a.setDuration(FLIP_MS);
            a.setStartDelay(order++ * STAGGER_MS);
            a.setInterpolator(new LinearInterpolator());
            a.addUpdateListener(v -> {
                card.t = (float) v.getAnimatedValue();
                invalidate();
            });
            card.anim = a;
            a.start();
        }
        invalidate();
    }

    void stopAnimations() {
        for (Card c : cards) {
            if (c.anim != null) c.anim.end();
            c.anim = null;
            c.t = 1f;
            c.prev = c.now;
        }
    }

    @Override
    protected void onDetachedFromWindow() {
        stopAnimations();
        super.onDetachedFromWindow();
    }

    @Override
    protected void onSizeChanged(int w, int h, int oldw, int oldh) {
        geometry = false;
    }

    private void measure() {
        geometry = true;
        float W = getWidth(), H = getHeight();
        if (W <= 0 || H <= 0) return;
        float size = style.font.sizePx;
        datePaint.setTextSize(Math.max(style.font2.sizePx, size * 0.12f));
        band = date == null ? 0 : Ink.capHeight(datePaint) * 2.8f;
        float inset = style.background != 0 ? Math.min(H, size) * 0.07f : 0;
        cardH = Math.min(H - band - 2 * inset, size * 1.12f);
        for (int pass = 0; pass < 2; pass++) {
            gap = cardH * 0.05f;
            colonW = cardH * 0.24f;
            merOn.setTextSize(Math.max(style.font2.sizePx, cardH * 0.13f));
            merOff.setTextSize(merOn.getTextSize());
            merW = showMeridiem ? Math.max(Ink.width(merOn, am), Ink.width(merOn, pmText)) + cardH * 0.16f : 0;
            float fixed = groups * gap + (groups - 1) * colonW + merW + 2 * inset;
            float n = groups * 2;
            float fill = (W - fixed) / n;
            cardW = Math.max(cardH * 0.62f, Math.min(cardH * (inset > 0 ? 1f : 0.92f), fill));
            if (n * cardW + fixed <= W + 0.5f) break;
            // Too narrow even for tall cards: scale the whole clock down.
            float k = W / (n * cardH * 0.62f + fixed);
            cardH *= Math.min(1f, k);
        }
        // Digit size: lining figures about 60 % of the card, never above the design size.
        digits.setTextSize(100f);
        float ratio = Ink.figureHeight(digits) / 100f;
        float ts = Math.min(size, cardH * 0.6f / Math.max(0.3f, ratio));
        digits.setTextSize(ts);
        float widest = 0;
        for (char c = '0'; c <= '9'; c++) widest = Math.max(widest, digits.measureText(String.valueOf(c)));
        if (widest > cardW * 0.86f) digits.setTextSize(ts * cardW * 0.86f / widest);
        baselineOffset = Ink.figureHeight(digits) / 2f;
        radius = style.radius > 0 ? Math.min(style.radius, cardW * 0.16f) : cardW * 0.08f;

        float total = groups * 2 * cardW + groups * gap + (groups - 1) * colonW + merW;
        // Inside a housing (panel background) the cards sit centered; bare cards follow align.
        left = inset > 0 ? (W - total) / 2f : Ink.alignX(style.align, 0, W, total);
        int valign = style.valign == Gravity.TOP && H < 2 * cardH ? Gravity.CENTER_VERTICAL : style.valign;
        top = Ink.alignY(valign, 0, H, cardH + band);
        float x = left;
        for (int g = 0; g < groups; g++) {
            cards[g * 2].x = x;
            cards[g * 2 + 1].x = x + cardW + gap;
            x += 2 * cardW + gap;
            if (g < groups - 1) x += colonW;
        }
    }

    @Override
    protected void onDraw(Canvas canvas) {
        if (!geometry) measure();
        if (cardH <= 0) return;
        float mid = top + cardH / 2f;
        for (Card card : cards) drawCard(canvas, card, mid);

        // Colons: two dots centered on the hinge gap.
        float r = Math.max(1.5f, cardH * 0.038f);
        for (int g = 0; g < groups - 1; g++) {
            float cx = cards[g * 2 + 1].x + cardW + colonW / 2f;
            canvas.drawCircle(cx, mid - cardH * 0.17f, r, colon);
            canvas.drawCircle(cx, mid + cardH * 0.17f, r, colon);
        }
        if (showMeridiem) {
            float x = cards[cards.length - 1].x + cardW + cardH * 0.16f;
            float cap = Ink.capHeight(merOn);
            canvas.drawText(am, x, mid - cardH * 0.08f, pm ? merOff : merOn);
            canvas.drawText(pmText, x, mid + cardH * 0.08f + cap, pm ? merOn : merOff);
        }
        if (date != null) {
            float w = Ink.width(datePaint, date);
            float total = groups * 2 * cardW + groups * gap + (groups - 1) * colonW + merW;
            float x = Ink.alignX(style.align, left, left + total, w);
            canvas.drawText(date, x, top + cardH + band * 0.5f + Ink.capHeight(datePaint) / 2f, datePaint);
        }
    }

    private void drawCard(Canvas canvas, Card card, float mid) {
        float l = card.x, t = top, rgt = l + cardW, b = top + cardH;
        if (card.t >= 1f) {
            half(canvas, card.now, l, t, true, 0);
            half(canvas, card.now, l, t, false, 0);
        } else if (card.t < 0.5f) {
            float u = card.t / 0.5f;
            float a = 90f * u * u;                       // accelerating fall
            half(canvas, card.now, l, t, true, 0.35f * (1f - u));
            half(canvas, card.prev, l, t, false, 0.22f * u);
            flap(canvas, card.prev, l, t, true, a, 0.5f * a / 90f);
        } else {
            float u = (card.t - 0.5f) / 0.5f;
            // From edge-on down to flat, with one small settle bounce.
            float a = (float) (90.0 * Math.abs(Math.cos(u * Math.PI * 1.5)) * (1 - u) * (1 - u));
            half(canvas, card.now, l, t, true, 0);
            half(canvas, card.prev, l, t, false, 0.22f);
            flap(canvas, card.now, l, t, false, a, 0.35f * a / 90f);
        }
        // Hinge: a dark split with a faint lit edge below it.
        float hw = Math.max(1f, Math.round(cardH * 0.014f));
        canvas.drawRect(l, mid - hw / 2f, rgt, mid + hw / 2f, hinge);
        canvas.drawRect(l, mid + hw / 2f, rgt, mid + hw / 2f + 1f, hingeLight);
        float peg = cardW * 0.035f;
        canvas.drawRect(l, mid - cardH * 0.035f, l + peg, mid + cardH * 0.035f, hinge);
        canvas.drawRect(rgt - peg, mid - cardH * 0.035f, rgt, mid + cardH * 0.035f, hinge);
    }

    /** Draws a static card half with optional darkening. */
    private void half(Canvas canvas, char c, float l, float t, boolean upper, float darken) {
        float mid = t + cardH / 2f;
        canvas.save();
        if (upper) canvas.clipRect(l, t, l + cardW, mid);
        else canvas.clipRect(l, mid, l + cardW, t + cardH);
        rect.set(l, t, l + cardW, t + cardH);
        canvas.drawRoundRect(rect, radius, radius, upper ? topFill : bottomFill);
        if (c != ' ') canvas.drawText(String.valueOf(c), l + cardW / 2f, mid + baselineOffset, digits);
        if (darken > 0.003f) {
            shade.setAlpha(Math.round(255 * Math.min(1f, darken)));
            canvas.drawRect(rect, shade);
        }
        canvas.restore();
    }

    /**
     * Draws a moving half rotated {@code angle}° toward the viewer about the hinge. The half's
     * four corners are projected with a pinhole camera and mapped with a perspective matrix.
     */
    private void flap(Canvas canvas, char c, float l, float t, boolean upper, float angle, float darken) {
        if (angle >= 89.5f) return;
        float mid = t + cardH / 2f, cx = l + cardW / 2f, h2 = cardH / 2f;
        double rad = Math.toRadians(angle);
        float distance = cardH * 3.2f;
        float depth = (float) (h2 * Math.sin(rad));            // how far the free edge comes forward
        float s = distance / Math.max(1f, distance - depth);   // nearer → larger
        float edge = (float) (h2 * Math.cos(rad)) * s;
        float far = upper ? mid - edge : mid + edge;
        float halfW = cardW / 2f * s;
        float near = upper ? t : t + cardH;
        // src: free edge corners then hinge corners.
        src[0] = l; src[1] = near; src[2] = l + cardW; src[3] = near;
        src[4] = l + cardW; src[5] = mid; src[6] = l; src[7] = mid;
        dst[0] = cx - halfW; dst[1] = far; dst[2] = cx + halfW; dst[3] = far;
        dst[4] = l + cardW; dst[5] = mid; dst[6] = l; dst[7] = mid;
        if (!matrix.setPolyToPoly(src, 0, dst, 0, 4)) return;
        canvas.save();
        canvas.concat(matrix);
        half(canvas, c, l, t, upper, darken);
        canvas.restore();
    }
}
