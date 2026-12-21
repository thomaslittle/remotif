package com.gathin.tvhome;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.util.AttributeSet;
import android.view.View;

/**
 * A flat rounded quota meter: dim track, filled portion, colour keyed to how much is used.
 * Draws itself so the fill animates cleanly with no nested layout measurement.
 */
public class UsageBar extends View {

    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final RectF rect = new RectF();
    private float fraction;

    public UsageBar(Context context) {
        this(context, null);
    }

    public UsageBar(Context context, AttributeSet attrs) {
        super(context, attrs);
        paint.setStyle(Paint.Style.FILL);
    }

    /** @param f fraction used, 0..1 */
    public void setFraction(float f) {
        fraction = Math.max(0f, Math.min(1f, f));
        invalidate();
    }

    private static int colorFor(float f) {
        if (f >= 0.9f) return 0xFFFF453A;   // nearly out
        if (f >= 0.7f) return 0xFFFF9F0A;   // getting close
        return 0xFFFFFFFF;
    }

    @Override
    protected void onDraw(Canvas canvas) {
        float h = getHeight();
        float w = getWidth();
        if (h <= 0 || w <= 0) return;
        float r = h / 2f;
        paint.setColor(0x26FFFFFF);
        rect.set(0f, 0f, w, h);
        canvas.drawRoundRect(rect, r, r, paint);
        if (fraction > 0f) {
            paint.setColor(colorFor(fraction));
            rect.set(0f, 0f, Math.max(h, w * fraction), h);   // keep a visible stub for tiny values
            canvas.drawRoundRect(rect, r, r, paint);
        }
    }
}
