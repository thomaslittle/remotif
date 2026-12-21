package com.gathin.tvhome;

import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.view.View;
import android.widget.TextView;

import org.json.JSONArray;
import org.json.JSONObject;
import com.gathin.tvhome.core.home.HomeLayout;

import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.net.HttpURLConnection;
import java.net.URL;

/**
 * Home-screen weather panel. Pulls current conditions from Open-Meteo, which needs no account
 * and no API key, and refreshes every 15 minutes while the launcher is resumed.
 *
 * Disabled or unconfigured cards are hidden on both Home and the screensaver.
 */
class WeatherPanel {

    private static final long REFRESH_MS = 15 * 60 * 1000L;
    private static final long STALE_MS = 10 * 60 * 1000L;

    private final TextView temp;
    private final TextView cond;
    private final TextView range;
    private final TextView place;
    private final View card;
    private String url;
    private boolean enabled;

    private final Handler handler = new Handler(Looper.getMainLooper());
    private boolean running;
    private boolean inFlight;
    private long lastSuccess;
    private long generation;

    private final Runnable refresh = new Runnable() {
        @Override
        public void run() {
            if (running) fetch();
            handler.postDelayed(this, REFRESH_MS);
        }
    };

    WeatherPanel(View card) {
        this.card = card;
        this.temp = card.findViewById(R.id.weatherTemp);
        this.cond = card.findViewById(R.id.weatherCond);
        this.range = card.findViewById(R.id.weatherRange);
        this.place = card.findViewById(R.id.weatherPlace);
        configureFromSettings(card.getContext());
    }

    /** Refresh the effective settings after a live Home edit or screen rebuild. */
    void configureFromSettings(android.content.Context context) {
        HomeLayout layout = HomeLayout.decode(
                Settings.Global.getString(context.getContentResolver(), HomeLayout.SETTING));
        HomeLayout.Weather live = layout == null ? null : layout.weather;
        String latitude = live == null ? context.getString(R.string.weather_latitude) : Double.toString(live.latitude);
        String longitude = live == null ? context.getString(R.string.weather_longitude) : Double.toString(live.longitude);
        String placeName = live == null ? context.getString(R.string.weather_place) : live.place;
        String units = live == null ? context.getString(R.string.weather_units) : live.units;
        boolean configured = live == null ? context.getResources().getBoolean(R.bool.show_weather) : live.enabled;
        configure(latitude, longitude, placeName, units, configured);
    }

    private void configure(String latitude, String longitude, String placeName, String units, boolean configured) {
        boolean nextEnabled = configured && validCoordinate(latitude, -90, 90)
                && validCoordinate(longitude, -180, 180)
                && ("celsius".equals(units) || "fahrenheit".equals(units));
        String nextUrl = "https://api.open-meteo.com/v1/forecast"
                + "?latitude=" + latitude.trim()
                + "&longitude=" + longitude.trim()
                + "&current=temperature_2m,weather_code"
                + "&daily=temperature_2m_max,temperature_2m_min"
                + "&temperature_unit=" + units
                + "&timezone=auto&forecast_days=1";
        if (nextEnabled == enabled && nextUrl.equals(url) && placeName.equals(place.getText().toString())) return;
        generation++;
        inFlight = false;
        lastSuccess = 0;
        this.place.setText(placeName);
        this.enabled = nextEnabled;
        card.setVisibility(View.GONE);
        this.url = nextUrl;
    }

    /** Called from onResume: refetch only if the reading has gone stale, then keep a 15-minute beat. */
    void start() {
        if (!enabled) return;
        running = true;
        handler.removeCallbacks(refresh);
        if (System.currentTimeMillis() - lastSuccess > STALE_MS) fetch();
        handler.postDelayed(refresh, REFRESH_MS);
    }

    /** Called from onPause. */
    void stop() {
        running = false;
        generation++;
        inFlight = false;
        handler.removeCallbacks(refresh);
    }

    private static boolean validCoordinate(String value, double min, double max) {
        try {
            double number = Double.parseDouble(value.trim());
            return !Double.isNaN(number) && !Double.isInfinite(number) && number >= min && number <= max;
        } catch (RuntimeException invalid) {
            return false;
        }
    }

    private void fetch() {
        if (inFlight) return;
        inFlight = true;
        final long requestGeneration = generation;
        final String target = url;
        new Thread(() -> {
            String body = null;
            HttpURLConnection conn = null;
            try {
                conn = (HttpURLConnection) new URL(target).openConnection();
                conn.setConnectTimeout(8000);
                conn.setReadTimeout(8000);
                conn.setRequestProperty("User-Agent", "tvhome");
                if (conn.getResponseCode() == HttpURLConnection.HTTP_OK) {
                    StringBuilder sb = new StringBuilder();
                    try (BufferedReader r = new BufferedReader(new InputStreamReader(conn.getInputStream(), "UTF-8"))) {
                        String line;
                        while ((line = r.readLine()) != null) sb.append(line);
                    }
                    body = sb.toString();
                }
            } catch (Exception ignored) {
                // Offline or the service is unreachable: keep whatever is on screen.
            } finally {
                if (conn != null) conn.disconnect();
            }
            final String payload = body;
            handler.post(() -> {
                if (requestGeneration != generation || !running) return;
                inFlight = false;
                if (payload != null) apply(payload);
            });
        }, "weather").start();
    }

    private void apply(String body) {
        try {
            JSONObject root = new JSONObject(body);
            JSONObject current = root.optJSONObject("current");
            if (current == null) return;
            double now = current.optDouble("temperature_2m", Double.NaN);
            if (Double.isNaN(now)) return;

            temp.setText(Math.round(now) + "\u00B0");
            cond.setText(describe(current.optInt("weather_code", -1)));

            JSONObject daily = root.optJSONObject("daily");
            JSONArray hi = daily == null ? null : daily.optJSONArray("temperature_2m_max");
            JSONArray lo = daily == null ? null : daily.optJSONArray("temperature_2m_min");
            if (hi != null && lo != null && hi.length() > 0 && lo.length() > 0) {
                range.setText("H " + Math.round(hi.optDouble(0)) + "\u00B0    L " + Math.round(lo.optDouble(0)) + "\u00B0");
            }
            lastSuccess = System.currentTimeMillis();
            card.setVisibility(View.VISIBLE);
        } catch (Exception ignored) {
            // Malformed response: leave the previous reading up.
        }
    }

    /** WMO weather codes as Open-Meteo returns them. */
    private static String describe(int code) {
        switch (code) {
            case 0: return "Clear";
            case 1: return "Mostly clear";
            case 2: return "Partly cloudy";
            case 3: return "Overcast";
            case 45:
            case 48: return "Fog";
            case 51:
            case 53:
            case 55: return "Drizzle";
            case 56:
            case 57: return "Freezing drizzle";
            case 61: return "Light rain";
            case 63: return "Rain";
            case 65: return "Heavy rain";
            case 66:
            case 67: return "Freezing rain";
            case 71: return "Light snow";
            case 73: return "Snow";
            case 75: return "Heavy snow";
            case 77: return "Snow grains";
            case 80: return "Light showers";
            case 81: return "Showers";
            case 82: return "Heavy showers";
            case 85:
            case 86: return "Snow showers";
            case 95: return "Thunderstorm";
            case 96:
            case 99: return "Thunderstorm, hail";
            default: return "—";
        }
    }
}
