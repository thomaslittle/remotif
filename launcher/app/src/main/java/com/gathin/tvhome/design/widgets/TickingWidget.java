package com.gathin.tvhome.design.widgets;

import android.view.View;

import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DesignWidget;
import com.gathin.tvhome.design.Style;

/**
 * Base for widgets that refresh with the wall clock. Subscriptions go through the host's
 * {@link DesignContext#onMinute}/{@link DesignContext#onSecond}; each start() opens a new
 * generation so ticks from an earlier start (or after stop) are ignored.
 */
abstract class TickingWidget implements DesignWidget {
    /** How often {@link #tick()} runs while started. */
    enum Rate { NONE, MINUTE, SECOND }

    protected final DesignContext ctx;
    protected final Style style;
    private int generation;
    private boolean running;

    TickingWidget(DesignContext ctx, Style style) {
        this.ctx = ctx;
        this.style = style;
    }

    protected abstract Rate rate();

    /** Refreshes the content for the current time. Called on main. */
    protected abstract void tick();

    protected void onStop() {}

    protected final boolean running() {
        return running;
    }

    @Override
    public final void start() {
        if (running) return;
        running = true;
        final int g = ++generation;
        tick();
        Runnable guarded = () -> {
            if (running && generation == g) tick();
        };
        switch (rate()) {
            case SECOND -> ctx.onSecond(guarded);
            case MINUTE -> ctx.onMinute(guarded);
            default -> { }
        }
    }

    @Override
    public final void stop() {
        if (!running) return;
        running = false;
        generation++;
        onStop();
    }

    static void describe(View v, CharSequence text) {
        v.setContentDescription(text);
    }
}
