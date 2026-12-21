package com.gathin.tvhome.companion;

import android.content.Context;
import android.content.SharedPreferences;
import android.util.Log;

import java.io.IOException;

/**
 * Process-wide owner of the TV companion server. The foreground service starts and stops it;
 * the activity and the launcher only read its state. One server per TV.
 */
public final class CompanionRuntime {
    private static final String TAG = "CompanionRuntime";
    public static final int DEFAULT_PORT = 8787;
    private static final String PREFS = "remotif_companion";
    private static final String KEY_ENABLED = "enabled";
    private static final String KEY_PORT = "port";
    private static CompanionServer server;
    private static String failure;

    private CompanionRuntime() {}

    public static synchronized int start(Context context) throws IOException {
        if (server != null && server.isRunning()) return server.port();
        int port = configuredPort(context);
        CompanionServer next = new CompanionServer(context.getApplicationContext());
        try {
            next.start(port);
        } catch (IOException e) {
            failure = e.getMessage();
            Log.w(TAG, "could not start the companion", e);
            throw e;
        }
        failure = null;
        server = next;
        return next.port();
    }

    public static synchronized void stop() {
        if (server != null) server.stop();
        server = null;
    }

    public static synchronized boolean running() {
        return server != null && server.isRunning();
    }

    public static synchronized int port() {
        return server == null ? DEFAULT_PORT : server.port();
    }

    public static int configuredPort(Context context) {
        return prefs(context).getInt(KEY_PORT, DEFAULT_PORT);
    }

    public static synchronized String baseUrl(Context context) {
        if (server != null && server.isRunning()) return server.baseUrl();
        return "http://" + CompanionServer.lanAddress() + ":" + configuredPort(context);
    }

    public static String failure() {
        return failure;
    }

    public static boolean enabled(Context context) {
        return prefs(context).getBoolean(KEY_ENABLED, false);
    }

    public static void setEnabled(Context context, boolean enabled) {
        prefs(context).edit().putBoolean(KEY_ENABLED, enabled).commit();
    }

    private static SharedPreferences prefs(Context context) {
        return context.getApplicationContext().getSharedPreferences(PREFS, Context.MODE_PRIVATE);
    }
}
