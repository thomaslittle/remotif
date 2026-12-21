package com.gathin.tvhome.design;

import android.content.Context;
import android.graphics.Path;
import android.graphics.RectF;
import android.widget.FrameLayout;

/**
 * The slot of a widget that opens a detail window: a focusable card. Its shape is the widget's
 * {@code card.focus} (the interactive card of a widget that paints several), else its
 * {@code card.outline} (canvas units relative to the widget's rect, so it can follow a card the
 * design paints elsewhere, e.g. Meridian's slanted Conditions panel), else its rect with the
 * widget's corner radius. Focus rings, the sheen, the shatter and the dark hole follow it.
 */
final class CardSlot extends FrameLayout implements FocusShape {
    private final float[] outline;
    private final boolean paintedElsewhere;
    private final float unit;
    private final float radius;

    CardSlot(Context context, float[] outline, boolean paintedElsewhere, float unit, float radius) {
        super(context);
        this.outline = outline;
        this.paintedElsewhere = paintedElsewhere;
        this.unit = unit;
        this.radius = radius;
    }

    /** True when {@code card.outline} names a card another widget paints, so focus must not grow it. */
    boolean paintedElsewhere() {
        return paintedElsewhere;
    }

    @Override
    public float focusShape(RectF out) {
        out.set(0, 0, getWidth(), getHeight());
        return radius > 0 ? radius : -1f;
    }

    @Override
    public boolean focusOutline(Path out) {
        if (outline == null) return false;
        out.rewind();
        for (int i = 0; i < outline.length; i += 2) {
            float x = outline[i] * unit, y = outline[i + 1] * unit;
            if (i == 0) out.moveTo(x, y);
            else out.lineTo(x, y);
        }
        out.close();
        return true;
    }

    /** The card's shape in the slot's own coordinates. */
    static void outlineOf(FrameLayout slot, Path out) {
        out.rewind();
        if (slot instanceof CardSlot && ((CardSlot) slot).focusOutline(out)) return;
        RectF r = new RectF(0, 0, slot.getWidth(), slot.getHeight());
        float radius = slot instanceof CardSlot ? ((CardSlot) slot).radius : 0f;
        if (radius > 0) out.addRoundRect(r, radius, radius, Path.Direction.CW);
        else out.addRect(r, Path.Direction.CW);
    }
}
