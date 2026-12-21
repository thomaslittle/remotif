package com.gathin.tvhome.design;

import android.view.View;

import java.util.Collections;
import java.util.List;

/**
 * One rendered widget. The host sizes {@link #view()} to the widget's rect, applies the panel
 * (background/border/radius/padding/opacity/shadow from {@link Style}) on a wrapper, plays the
 * entrance, and calls start/stop with the surface lifecycle.
 */
public interface DesignWidget {

    /** Content view, laid out MATCH_PARENT inside the host's padded panel wrapper. */
    View view();

    /** True for a background-decoration canvas that belongs in the glass backdrop. */
    default boolean backdropDecoration() {
        return false;
    }

    /** Begin ticking/fetching. Called on main after the view is attached. */
    default void start() {}

    /** Stop all callbacks and fetches. May be followed by start() again. */
    default void stop() {}

    /**
     * Focusable children (tiles/actions) in navigation order, for dock/applist/system.
     * The host routes D-pad between widgets; inside a widget, the widget handles movement.
     */
    default List<View> focusables() {
        return Collections.emptyList();
    }

    /**
     * Requests focus on the child nearest to the given screen point (entering from a direction),
     * or the first/remembered child. Return false when nothing can take focus.
     */
    default boolean focusEntering(float screenX, float screenY) {
        List<View> items = focusables();
        return !items.isEmpty() && items.get(0).requestFocus();
    }

    /** Builds a widget for one node; returns null for an unknown/unsupported type. */
    interface Factory {
        DesignWidget create(com.gathin.tvhome.core.doc.WidgetNode node, Style style, DesignContext ctx);
    }
}
