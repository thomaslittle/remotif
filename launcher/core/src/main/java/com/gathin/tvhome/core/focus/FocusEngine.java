package com.gathin.tvhome.core.focus;

import com.gathin.tvhome.core.doc.Override;
import com.gathin.tvhome.core.doc.ThemeDocument;
import com.gathin.tvhome.core.geom.DeviceRect;
import com.gathin.tvhome.core.geom.Dir;
import com.gathin.tvhome.core.spec.Axis;
import java.util.List;
import java.util.Map;
import java.util.Optional;

/** Directional focus derived from rounded device rectangles and document order. */
public final class FocusEngine {
    private FocusEngine() {}

    /**
     * Find the next widget, retaining the first candidate on an equal score.
     * The order must contain only visible, focusable IDs in document order;
     * rects is a lookup and may contain other widgets. A focused scope owns
     * navigation along its axis, including overrides.
     */
    public static Optional<String> focusTarget(String focused, Dir dir, Optional<Axis> scopeAxis,
            Map<String, DeviceRect> rects, List<String> order, List<Override> overrides) {
        if ((scopeAxis.orElse(null) == Axis.HORIZONTAL && (dir == Dir.LEFT || dir == Dir.RIGHT))
                || (scopeAxis.orElse(null) == Axis.VERTICAL && (dir == Dir.UP || dir == Dir.DOWN))) {
            return Optional.empty();
        }

        for (var entry : overrides) {
            if (entry.from().equals(focused) && dir.wire().equals(entry.dir())) {
                return Optional.of(entry.to());
            }
        }

        var current = rects.get(focused);
        if (current == null) {
            return Optional.empty();
        }
        // Widen before arithmetic to match Rust i64 for all int device coordinates.
        long cx2 = 2L * current.left() + current.width();
        long cy2 = 2L * current.top() + current.height();
        String best = null;
        long bestScore = Long.MAX_VALUE;
        for (String id : order) {
            if (id.equals(focused)) {
                continue;
            }
            var candidate = rects.get(id);
            if (candidate == null) {
                continue;
            }
            long dx2 = 2L * candidate.left() + candidate.width() - cx2;
            long dy2 = 2L * candidate.top() + candidate.height() - cy2;
            long primary = switch (dir) {
                case LEFT -> -dx2;
                case RIGHT -> dx2;
                case UP -> -dy2;
                case DOWN -> dy2;
            };
            if (primary <= 0) {
                continue;
            }
            long cross = switch (dir) {
                case LEFT, RIGHT -> dy2;
                case UP, DOWN -> dx2;
            };
            long score2 = primary + 2L * Math.abs(cross);
            if (score2 < bestScore) {
                best = id;
                bestScore = score2;
            }
        }
        return Optional.ofNullable(best);
    }

    /** Prefer the named eligible widget, then the first eligible widget in order. */
    public static Optional<String> initialFocus(ThemeDocument doc, String surface) {
        String first = null;
        for (var widget : doc.widgets(surface)) {
            if (!widget.visible() || !widget.focusable()) {
                continue;
            }
            if (widget.id().equals(doc.focus().initial())) {
                return Optional.of(widget.id());
            }
            if (first == null) {
                first = widget.id();
            }
        }
        return Optional.ofNullable(first);
    }
}
