package com.gathin.tvhome.media;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.function.Consumer;

/** One runtime-owned store, shared by Home, screensaver and paired transports. No timers or I/O. */
public final class MediaStore {
    private final Object lock = new Object();
    private final List<Subscription> listeners = new ArrayList<>();
    private final ArrayDeque<Delivery> pending = new ArrayDeque<>();
    private MediaSnapshot current = MediaSnapshot.empty(MediaSnapshot.Access.DISABLED, 0);
    private boolean draining;

    public MediaSnapshot snapshot() {
        synchronized (lock) { return current; }
    }

    /** Incoming revision is ignored. Observation time alone neither replaces nor emits state. */
    public boolean update(MediaSnapshot candidate) {
        Objects.requireNonNull(candidate, "candidate");
        boolean startDrain;
        synchronized (lock) {
            if (current.sameContent(candidate)) return false;
            current = candidate.withRevision(current.revision + 1);
            pending.addLast(new Delivery(current, new ArrayList<>(listeners)));
            startDrain = !draining;
            draining = true;
        }
        if (startDrain) drain();
        return true;
    }

    /**
     * Emits current state synchronously, then changes on the publishing/draining thread.
     * Consumers should return promptly and dispatch UI work to their own thread.
     * Unsubscribe is idempotent; an already running callback may finish.
     */
    public Runnable subscribe(Consumer<MediaSnapshot> listener) {
        Subscription subscription = new Subscription(Objects.requireNonNull(listener, "listener"));
        MediaSnapshot initial;
        synchronized (lock) {
            listeners.add(subscription);
            initial = current;
        }
        subscription.emit(initial);
        return () -> {
            synchronized (lock) {
                subscription.active = false;
                listeners.remove(subscription);
            }
        };
    }

    private void drain() {
        while (true) {
            Delivery delivery;
            synchronized (lock) {
                delivery = pending.pollFirst();
                if (delivery == null) {
                    draining = false;
                    return;
                }
            }
            for (Subscription subscription : delivery.listeners) subscription.emit(delivery.value);
        }
    }

    private static final class Subscription {
        final Consumer<MediaSnapshot> listener;
        volatile boolean active = true;
        long lastRevision = -1;

        Subscription(Consumer<MediaSnapshot> listener) { this.listener = listener; }

        synchronized void emit(MediaSnapshot value) {
            // Also prevents an old initial emission overtaking a concurrent update.
            if (!active || value.revision <= lastRevision) return;
            lastRevision = value.revision;
            try { listener.accept(value); }
            catch (RuntimeException ignored) {
                // A failed subscriber must not block other consumers or poison future delivery.
            }
        }
    }

    private static final class Delivery {
        final MediaSnapshot value;
        final List<Subscription> listeners;

        Delivery(MediaSnapshot value, List<Subscription> listeners) {
            this.value = value;
            this.listeners = listeners;
        }
    }
}
