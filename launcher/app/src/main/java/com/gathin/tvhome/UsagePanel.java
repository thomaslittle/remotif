package com.gathin.tvhome;

import android.os.Handler;
import android.os.Looper;
import android.view.LayoutInflater;
import android.view.View;
import android.widget.LinearLayout;
import android.widget.TextView;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.ArrayList;
import java.util.List;

/**
 * Home-screen usage panel for data from a user-supplied LAN JSON endpoint.
 *
 * <p>The TV requests {@code /usage} from the configured host every five minutes while
 * resumed. The endpoint's implementation is supplied by the user; this app does not
 * handle account credentials or provider tokens.
 */
class UsagePanel {

    private static final long REFRESH_MS = 300_000L;
    private static final long STALE_MS = 240_000L;

    /** One rendered quota row. */
    private static class Row {
        String label;
        String reset;
        String percent;
        float fraction;
        boolean stale;
    }

    private final View card;
    private final LayoutInflater inflater;
    private final String url;
    private final boolean enabled;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private boolean running;
    private boolean inFlight;
    private long lastGood;

    private final Runnable refresh = new Runnable() {
        @Override
        public void run() {
            if (running) fetch();
            handler.postDelayed(this, REFRESH_MS);
        }
    };

    UsagePanel(View card, String host, int port) {
        this.card = card;
        this.inflater = LayoutInflater.from(card.getContext());
        this.url = "http://" + host + ":" + port + "/usage";
        this.enabled = card.getResources().getBoolean(R.bool.show_usage)
                && !host.trim().isEmpty() && port > 0 && port <= 65535;
        card.setVisibility(enabled ? View.VISIBLE : View.GONE);
        if (!enabled) return;
        // Something sensible before the first poll lands, so the card is never empty glass.
        List<Row> pending = new ArrayList<>();
        pending.add(placeholder("Loading"));
        apply(pending);
    }

    void start() {
        if (!enabled) return;
        running = true;
        handler.removeCallbacks(refresh);
        if (System.currentTimeMillis() - lastGood > STALE_MS) fetch();
        handler.postDelayed(refresh, REFRESH_MS);
    }

    void stop() {
        running = false;
        handler.removeCallbacks(refresh);
    }

    // ---- transport -----------------------------------------------------------------------------

    private void fetch() {
        if (inFlight) return;
        inFlight = true;
        final String target = url;
        new Thread(() -> {
            String body = null;
            HttpURLConnection conn = null;
            try {
                conn = (HttpURLConnection) new URL(target).openConnection();
                conn.setConnectTimeout(4000);
                conn.setReadTimeout(6000);
                if (conn.getResponseCode() == HttpURLConnection.HTTP_OK) {
                    StringBuilder sb = new StringBuilder();
                    try (BufferedReader r = new BufferedReader(new InputStreamReader(conn.getInputStream(), "UTF-8"))) {
                        String line;
                        while ((line = r.readLine()) != null) sb.append(line);
                    }
                    body = sb.toString();
                }
            } catch (Exception ignored) {
                // Endpoint unreachable: fall through to the offline state.
            } finally {
                if (conn != null) conn.disconnect();
            }
            final String payload = body;
            handler.post(() -> {
                inFlight = false;
                if (payload != null) render(payload);
                else renderUnreachable();
            });
        }, "usage").start();
    }

    // ---- rendering -----------------------------------------------------------------------------

    private void render(String body) {
        List<Row> rows = new ArrayList<>();
        try {
            JSONObject root = new JSONObject(body);
            JSONArray providers = root.optJSONArray("providers");
            long now = System.currentTimeMillis() / 1000L;
            for (int i = 0; providers != null && i < providers.length(); i++) {
                JSONObject provider = providers.optJSONObject(i);
                if (provider == null) continue;
                String name = provider.optString("name", "?");
                boolean stale = provider.optBoolean("stale", false);
                JSONArray windows = provider.optJSONArray("windows");
                int shown = 0;
                for (int w = 0; windows != null && w < windows.length(); w++) {
                    JSONObject window = windows.optJSONObject(w);
                    if (window == null) continue;
                    double percent = window.optDouble("percent", Double.NaN);
                    if (Double.isNaN(percent)) continue;
                    Row row = new Row();
                    row.label = name + "  " + window.optString("scope", "");
                    row.percent = Math.round(percent) + "%";
                    row.fraction = (float) (percent / 100.0);
                    row.stale = stale;
                    long resets = window.optLong("resetsAt", 0L);
                    row.reset = resets > 0 ? until(resets - now) : "";
                    rows.add(row);
                    shown++;
                }
                if (shown == 0) {
                    Row row = new Row();
                    row.label = name;
                    row.percent = "—";
                    row.fraction = 0f;
                    row.reset = provider.optString("error", "no data");
                    rows.add(row);
                }
            }
            if (rows.isEmpty()) rows.add(placeholder("No data"));
        } catch (Exception e) {
            rows.add(placeholder("Bad response"));
        }
        lastGood = System.currentTimeMillis();
        apply(rows);
    }

    private void renderUnreachable() {
        List<Row> rows = new ArrayList<>();
        rows.add(placeholder("PC offline"));
        apply(rows);
    }

    private static Row placeholder(String text) {
        Row row = new Row();
        row.label = text;
        row.percent = "—";
        row.fraction = 0f;
        row.reset = "";
        return row;
    }

    /** Reuses the rows when the shape is unchanged, so a poll never makes the card jump. */
    private void apply(List<Row> rows) {
        LinearLayout box = (LinearLayout) card;
        boolean reuse = box.getChildCount() == rows.size();
        if (reuse) {
            for (int i = 0; i < rows.size(); i++) {
                View child = box.getChildAt(i);
                TextView label = child.findViewById(R.id.usageLabel);
                if (!rows.get(i).label.contentEquals(label.getText())) {
                    reuse = false;
                    break;
                }
            }
        }
        if (!reuse) {
            box.removeAllViews();
            for (Row row : rows) {
                View view = inflater.inflate(R.layout.item_usage, box, false);
                ((TextView) view.findViewById(R.id.usageLabel)).setText(row.label);
                box.addView(view);
            }
        }
        for (int i = 0; i < rows.size(); i++) {
            View child = box.getChildAt(i);
            Row row = rows.get(i);
            // Dim a stale reading rather than hiding it: the number is the last known one.
            child.setAlpha(row.stale ? 0.55f : 1f);
            ((TextView) child.findViewById(R.id.usagePct)).setText(row.percent);
            TextView reset = child.findViewById(R.id.usageReset);
            reset.setText(row.reset);
            reset.setVisibility(row.reset.isEmpty() ? View.GONE : View.VISIBLE);
            ((UsageBar) child.findViewById(R.id.usageBar)).setFraction(row.fraction);
        }
    }

    /** "3h 40m", "5d 6h" - a quota window is always hours to days away. */
    private static String until(long seconds) {
        if (seconds <= 0) return "now";
        long days = seconds / 86400;
        long hours = (seconds % 86400) / 3600;
        long minutes = (seconds % 3600) / 60;
        if (days > 0) return days + "d " + hours + "h";
        if (hours > 0) return hours + "h " + minutes + "m";
        return Math.max(1, minutes) + "m";
    }
}
