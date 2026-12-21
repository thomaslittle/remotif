package com.gathin.tvhome.core.geom;

import com.gathin.tvhome.core.doc.Rect;
import com.gathin.tvhome.core.doc.ThemeDocument;
import com.gathin.tvhome.core.spec.WidgetSpec;
import java.util.LinkedHashMap;
import java.util.Map;

/** Uniform canvas-to-device scaling with half-away-from-zero edge rounding. */
public final class Geometry {
    public static final int CANVAS_WIDTH = 1920;
    public static final int CANVAS_HEIGHT = 1080;

    private Geometry() {}

    public static int roundHalfAway(double value) {
        return (int) (value < 0 ? Math.ceil(value - 0.5) : Math.floor(value + 0.5));
    }

    public static DeviceRect scaleRect(Rect rect, int deviceWidth, int minWidth, int minHeight) {
        return scaleRectWithScale(rect, (double) deviceWidth / CANVAS_WIDTH, minWidth, minHeight);
    }

    private static DeviceRect scaleRectWithScale(Rect rect, double scale, int minWidth, int minHeight) {
        int left = roundHalfAway(rect.x() * scale);
        int top = roundHalfAway(rect.y() * scale);
        int right = roundHalfAway(((double) rect.x() + rect.w()) * scale);
        int bottom = roundHalfAway(((double) rect.y() + rect.h()) * scale);
        return new DeviceRect(left, top, Math.max(right - left, minWidth),
                Math.max(bottom - top, minHeight));
    }

    /** Place every widget, including hidden and unknown types, in document order. */
    public static Map<String, DeviceRect> scaleSurface(ThemeDocument doc, String surface,
            int deviceWidth, Map<String, WidgetSpec> specs) {
        double scale = (double) deviceWidth / CANVAS_WIDTH;
        Map<String, DeviceRect> result = new LinkedHashMap<>();
        for (var widget : doc.widgets(surface)) {
            var spec = specs.get(widget.typeName());
            int minWidth = spec == null ? 1 : spec.minWidth();
            int minHeight = spec == null ? 1 : spec.minHeight();
            result.put(widget.id(), scaleRectWithScale(widget.resolvedRect(specs), scale,
                    minWidth, minHeight));
        }
        return result;
    }
}
