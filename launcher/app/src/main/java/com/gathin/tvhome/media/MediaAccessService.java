package com.gathin.tvhome.media;

import android.service.notification.NotificationListenerService;

import java.util.ArrayList;
import java.util.List;
import java.util.Objects;

/**
 * Source-only access lifecycle signal. Intentionally NOT registered in the manifest yet.
 * No notification callbacks, contents, controls, grant requests or automatic rebinds.
 * Coordinator must register only with a reviewed TV/phone-accessible native consent flow.
 */
public final class MediaAccessService extends NotificationListenerService {
    private static final List<Runnable> listeners = new ArrayList<>();
    private static boolean connected;

    static synchronized boolean connected() { return connected; }

    /** Android main-thread lifecycle only. Returns an idempotent removal handle. */
    static synchronized Runnable subscribe(Runnable changed) {
        listeners.add(Objects.requireNonNull(changed));
        return () -> { synchronized (MediaAccessService.class) { listeners.remove(changed); } };
    }

    private static void connection(boolean value) {
        List<Runnable> copy;
        synchronized (MediaAccessService.class) {
            if (connected == value) return;
            connected = value; copy = new ArrayList<>(listeners);
        }
        for (Runnable changed : copy) {
            synchronized (MediaAccessService.class) { if (!listeners.contains(changed)) continue; }
            try { changed.run(); } catch (RuntimeException ignored) { }
        }
    }

    @Override public void onListenerConnected() { super.onListenerConnected(); connection(true); }
    @Override public void onListenerDisconnected() { connection(false); super.onListenerDisconnected(); }
    @Override public void onDestroy() { connection(false); super.onDestroy(); }
}
