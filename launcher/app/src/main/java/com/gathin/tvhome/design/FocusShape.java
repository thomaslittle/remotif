package com.gathin.tvhome.design;

import android.graphics.Path;
import android.graphics.RectF;

/**
 * A focusable tile whose visible shape is smaller than its view (e.g. a circular icon plate above
 * a label). Glow and outline focus follow this shape instead of the whole view.
 */
public interface FocusShape {
    /**
     * Writes the shape's bounds in the view's own coordinates into {@code out} and returns its
     * corner radius in pixels, or returns a negative value to use the whole view.
     */
    float focusShape(RectF out);

    /**
     * Writes the exact outline of a shape that is not a rounded rectangle (a slanted card) into
     * {@code out}, in the view's own coordinates. Focus rings and the {@code shatter} launch follow
     * it. Returns false when {@link #focusShape} describes the shape.
     */
    default boolean focusOutline(Path out) {
        return false;
    }
}
