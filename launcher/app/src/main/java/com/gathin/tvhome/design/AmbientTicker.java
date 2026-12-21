package com.gathin.tvhome.design;

import android.view.Choreographer;

import java.util.ArrayList;
import java.util.List;

/**
 * The single clock behind continuous motion (ambient backgrounds, overlays, widget loops). It
 * rides vsync but dispatches at most ~30 times a second, and only while the surface is started.
 */
final class AmbientTicker implements Choreographer.FrameCallback {
    interface Listener {
        /** {@code seconds} since this ticker was created, on the main thread. */
        void onTick(double seconds);
    }

    private static final long FRAME_NS = 33_000_000L;

    private final List<Listener> listeners = new ArrayList<>();
    private final long origin = System.nanoTime();
    private long last;
    private boolean running;

    void add(Listener listener) {
        listeners.add(listener);
    }

    void clear() {
        listeners.clear();
    }

    boolean isEmpty() {
        return listeners.isEmpty();
    }

    void start() {
        if (running || listeners.isEmpty()) return;
        running = true;
        last = 0;
        Choreographer.getInstance().postFrameCallback(this);
    }

    void stop() {
        running = false;
        Choreographer.getInstance().removeFrameCallback(this);
    }

    @Override
    public void doFrame(long frameTimeNanos) {
        if (!running) return;
        if (frameTimeNanos - last >= FRAME_NS - 2_000_000L) {
            last = frameTimeNanos;
            double seconds = (frameTimeNanos - origin) / 1e9;
            for (int i = 0; i < listeners.size(); i++) listeners.get(i).onTick(seconds);
        }
        Choreographer.getInstance().postFrameCallback(this);
    }
}
