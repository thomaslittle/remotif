package com.gathin.tvhome.design;

import android.content.Context;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;

import com.google.gson.JsonObject;

import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.Map;
import java.util.TreeMap;

/**
 * What the design's script-defined widgets report about themselves: compile errors with the path of
 * the offending field, data fetch results and budget overruns, written to
 * {@code files/diagnostics/widgets.json} (read by the {@code read_shader_diagnostics} MCP tool) so an
 * author can fix a widget without guessing. Writes are coalesced on the main thread.
 */
public final class WidgetDiagnostics {
    private static final Map<String, JsonObject> ENTRIES = new TreeMap<>();
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static Context context;
    private static boolean pending;

    private WidgetDiagnostics() {}

    public static synchronized void put(Context c, String widgetId, JsonObject status) {
        context = c.getApplicationContext();
        ENTRIES.put(widgetId, status);
        if (pending) return;
        pending = true;
        MAIN.postDelayed(WidgetDiagnostics::flush, 400);
    }

    private static synchronized void flush() {
        pending = false;
        File files = context == null ? null : context.getExternalFilesDir(null);
        if (files == null) return;
        try {
            JsonObject root = new JsonObject();
            for (Map.Entry<String, JsonObject> e : ENTRIES.entrySet()) root.add(e.getKey(), e.getValue());
            root.addProperty("updatedAt", System.currentTimeMillis());
            File dir = new File(files, "diagnostics");
            if (!dir.isDirectory() && !dir.mkdirs()) return;
            File tmp = new File(dir, "widgets.json.tmp");
            try (FileOutputStream out = new FileOutputStream(tmp)) {
                out.write(root.toString().getBytes(StandardCharsets.UTF_8));
            }
            if (!tmp.renameTo(new File(dir, "widgets.json"))) Log.w("WidgetDiagnostics", "could not publish widgets.json");
        } catch (Exception e) {
            Log.w("WidgetDiagnostics", "widgets.json not written", e);
        }
    }
}
