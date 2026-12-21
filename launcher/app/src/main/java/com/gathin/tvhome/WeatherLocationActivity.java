package com.gathin.tvhome;

import android.Manifest;
import android.app.Activity;
import android.content.Context;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.content.res.ColorStateList;
import android.location.Geocoder;
import android.location.Location;
import android.location.LocationManager;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.view.Gravity;
import android.graphics.Typeface;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

import com.gathin.tvhome.core.home.HomeLayout;
import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.net.HttpURLConnection;
import java.net.URL;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * Weather location: the place used by the Home weather panel, the screensaver and every design
 * weather widget that does not carry its own location.
 *
 * <p>The person chooses an explicit action: search for a city/ZIP, or ask the TV for its
 * approximate network location. There is no IP lookup and no silent location read. Open-Meteo
 * receives only the chosen coordinates (rounded to three decimals) for the forecast and the typed
 * city text for the search; neither is sent anywhere else.
 */
public class WeatherLocationActivity extends Activity {
    private static final int REQUEST_LOCATION = 41;

    private TextView current;
    private TextView status;
    private EditText query;
    private LinearLayout results;
    private final Handler main = new Handler(Looper.getMainLooper());
    private Typeface outfit;
    private Typeface outfitBold;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        outfit = TvType.regular(this);
        outfitBold = TvType.bold(this);
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setPadding(dp(60), dp(36), dp(60), dp(24));
        root.setBackgroundColor(Color.rgb(20, 17, 13));

        LinearLayout brand = new LinearLayout(this);
        brand.setGravity(Gravity.CENTER_VERTICAL);
        android.widget.ImageView mark = new android.widget.ImageView(this);
        mark.setImageResource(R.drawable.brand_mark);
        brand.addView(mark, new LinearLayout.LayoutParams(dp(26), dp(26)));
        TextView word = label("Remotif", 22, Color.rgb(244, 236, 223));
        word.setTypeface(outfitBold);
        word.setPadding(dp(10), 0, 0, 0);
        brand.addView(word);
        root.addView(brand);

        TextView eyebrow = label("WEATHER LOCATION", 15, Color.rgb(232, 163, 26));
        eyebrow.setTypeface(outfitBold);
        eyebrow.setPadding(0, dp(22), 0, 0);
        root.addView(eyebrow);
        TextView title = label("Weather location", 38, Color.rgb(244, 236, 223));
        title.setTypeface(outfitBold);
        root.addView(title);
        TextView explain = label(
                "Used by the Home panel, screensaver and design widgets. Nothing is guessed from your network address.",
                17, Color.rgb(200, 187, 168));
        explain.setPadding(0, dp(6), 0, dp(14));
        root.addView(explain);

        current = label("", 20, Color.rgb(244, 236, 223));
        current.setTypeface(outfitBold);
        current.setPadding(0, 0, 0, dp(4));
        root.addView(current);
        status = label("", 16, Color.rgb(200, 187, 168));
        status.setPadding(0, 0, 0, dp(14));
        root.addView(status);

        root.addView(button("Use this TV's approximate location", this::askForLocation, true));
        TextView note = label("Approximate network area · most TVs have no GPS", 14,
                Color.rgb(200, 187, 168));
        note.setPadding(dp(4), 0, 0, dp(12));
        root.addView(note);

        LinearLayout searchRow = new LinearLayout(this);
        searchRow.setOrientation(LinearLayout.HORIZONTAL);
        searchRow.setGravity(Gravity.CENTER_VERTICAL);
        query = new EditText(this);
        query.setHint("Search a city or ZIP");
        query.setSingleLine(true);
        query.setTypeface(outfit);
        query.setTextSize(18);
        query.setBackground(rounded(0xFF17181C, false));
        query.setPadding(dp(18), 0, dp(16), 0);
        query.setTextColor(Color.WHITE);
        query.setHintTextColor(Color.rgb(160, 150, 136));
        LinearLayout.LayoutParams field = new LinearLayout.LayoutParams(0, dp(58), 1f);
        field.rightMargin = dp(12);
        searchRow.addView(query, field);
        searchRow.addView(button("Search", this::search, true));
        root.addView(searchRow);

        results = new LinearLayout(this);
        results.setOrientation(LinearLayout.VERTICAL);
        results.setPadding(0, dp(10), 0, dp(6));
        root.addView(results);

        root.addView(button("Remove weather location", this::clear, false));

        setContentView(root);
        refresh();
    }

    private void refresh() {
        HomeLayout layout = HomeLayout.decode(
                Settings.Global.getString(getContentResolver(), HomeLayout.SETTING));
        HomeLayout.Weather weather = layout == null ? null : layout.weather;
        if (weather == null || !weather.enabled) {
            current.setText("No place set. Weather stays hidden.");
        } else {
            current.setText(String.format(Locale.getDefault(), "Set to %s · %.3f, %.3f",
                    weather.place, weather.latitude, weather.longitude));
        }
        status.setText("");
    }

    private void askForLocation() {
        if (checkSelfPermission(Manifest.permission.ACCESS_COARSE_LOCATION)
                != PackageManager.PERMISSION_GRANTED) {
            status.setText("Android will ask for permission to use this TV's approximate network location.");
            requestPermissions(new String[]{Manifest.permission.ACCESS_COARSE_LOCATION}, REQUEST_LOCATION);
            return;
        }
        readNetworkLocation();
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] granted) {
        super.onRequestPermissionsResult(requestCode, permissions, granted);
        if (requestCode != REQUEST_LOCATION) return;
        if (granted.length > 0 && granted[0] == PackageManager.PERMISSION_GRANTED) {
            readNetworkLocation();
        } else {
            status.setText("Permission was not granted. Search for a city instead.");
        }
    }

    private void readNetworkLocation() {
        LocationManager manager = (LocationManager) getSystemService(Context.LOCATION_SERVICE);
        if (manager == null || !manager.isProviderEnabled(LocationManager.NETWORK_PROVIDER)) {
            status.setText("This TV has no network location provider. Search for a city instead.");
            return;
        }
        status.setText("Asking the TV for its approximate network location…");
        try {
            Location last = manager.getLastKnownLocation(LocationManager.NETWORK_PROVIDER);
            if (last != null && System.currentTimeMillis() - last.getTime() < 10 * 60_000L) {
                saveFromDevice(last);
                return;
            }
            manager.requestSingleUpdate(LocationManager.NETWORK_PROVIDER, location -> {
                if (location == null) {
                    main.post(() -> status.setText("The TV did not return an approximate location. Search for a city instead."));
                    return;
                }
                saveFromDevice(location);
            }, Looper.getMainLooper());
        } catch (SecurityException denied) {
            status.setText("Location permission is missing. Search for a city instead.");
        } catch (RuntimeException unavailable) {
            status.setText("Network location is unavailable on this TV. Search for a city instead.");
        }
    }

    private void saveFromDevice(Location location) {
        String place = "Approximate area";
        try {
            if (Geocoder.isPresent()) {
                List<android.location.Address> found = new Geocoder(this, Locale.getDefault())
                        .getFromLocation(location.getLatitude(), location.getLongitude(), 1);
                if (found != null && !found.isEmpty()) {
                    android.location.Address address = found.get(0);
                    String city = address.getLocality() != null ? address.getLocality() : address.getSubAdminArea();
                    if (city != null && !city.trim().isEmpty()) place = city.trim();
                }
            }
        } catch (Exception ignored) {
        }
        save(location.getLatitude(), location.getLongitude(), place);
        status.setText("Saved " + place + " from the TV's approximate network location. Not GPS.");
    }

    private void search() {
        String text = query.getText().toString().trim();
        if (text.isEmpty()) {
            status.setText("Type a city or ZIP first.");
            return;
        }
        status.setText("Searching for “" + text + "”…");
        results.removeAllViews();
        new Thread(() -> {
            List<JsonObject> places = geocode(text);
            main.post(() -> showResults(text, places));
        }, "weather-geocode").start();
    }

    private void showResults(String text, List<JsonObject> places) {
        results.removeAllViews();
        if (places.isEmpty()) {
            status.setText("No place matched “" + text + "”. Try a nearby city.");
            return;
        }
        status.setText("Choose the right place:");
        for (JsonObject place : places) {
            String name = place.get("name").getAsString();
            String admin = place.has("admin1") ? place.get("admin1").getAsString() : "";
            String country = place.has("country") ? place.get("country").getAsString() : "";
            String labelText = name + (admin.isEmpty() ? "" : ", " + admin) + (country.isEmpty() ? "" : ", " + country);
            Button choice = button(labelText, () -> {
                double lat = place.get("latitude").getAsDouble();
                double lon = place.get("longitude").getAsDouble();
                save(lat, lon, name);
                status.setText("Saved " + labelText + ".");
            }, false);
            results.addView(choice);
        }
    }

    private void save(double latitude, double longitude, String place) {
        HomeLayout currentLayout = HomeLayout.decode(
                Settings.Global.getString(getContentResolver(), HomeLayout.SETTING));
        JsonObject layout = new JsonObject();
        String raw = Settings.Global.getString(getContentResolver(), HomeLayout.SETTING);
        if (raw != null && !raw.trim().isEmpty() && !raw.trim().equals("null")) {
            try {
                layout = JsonParser.parseString(new String(hex(raw), StandardCharsets.UTF_8)).getAsJsonObject();
            } catch (RuntimeException ignored) {
            }
        }
        JsonObject weather = new JsonObject();
        weather.addProperty("enabled", true);
        weather.addProperty("latitude", Math.round(latitude * 1000.0) / 1000.0);
        weather.addProperty("longitude", Math.round(longitude * 1000.0) / 1000.0);
        weather.addProperty("place", place.length() > 60 ? place.substring(0, 60) : place);
        // Keep the units already chosen; a first save takes the TV's configured default.
        weather.addProperty("units", currentLayout != null && currentLayout.weather != null
                ? currentLayout.weather.units : getString(R.string.weather_units));
        layout.add("weather", weather);
        String encoded = hexEncode(layout.toString().getBytes(StandardCharsets.UTF_8));
        try {
            Settings.Global.putString(getContentResolver(), HomeLayout.SETTING, encoded);
            refresh();
        } catch (RuntimeException refused) {
            status.setText("The TV refused the setting write. Weather was not changed.");
        }
    }

    private void clear() {
        String raw = Settings.Global.getString(getContentResolver(), HomeLayout.SETTING);
        if (raw == null || raw.trim().isEmpty()) {
            refresh();
            return;
        }
        try {
            JsonObject layout = JsonParser.parseString(new String(hex(raw), StandardCharsets.UTF_8)).getAsJsonObject();
            layout.remove("weather");
            Settings.Global.putString(getContentResolver(), HomeLayout.SETTING,
                    hexEncode(layout.toString().getBytes(StandardCharsets.UTF_8)));
            refresh();
            status.setText("Weather location removed; weather stays hidden.");
        } catch (RuntimeException refused) {
            status.setText("The TV refused the setting write. Weather was not changed.");
        }
    }

    private List<JsonObject> geocode(String text) {
        List<JsonObject> places = new ArrayList<>();
        HttpURLConnection connection = null;
        try {
            String url = "https://geocoding-api.open-meteo.com/v1/search?count=4&language=en&format=json&name="
                    + URLEncoder.encode(text, "UTF-8");
            connection = (HttpURLConnection) new URL(url).openConnection();
            connection.setConnectTimeout(8000);
            connection.setReadTimeout(8000);
            connection.setRequestProperty("User-Agent", "Remotif");
            if (connection.getResponseCode() != 200) return places;
            StringBuilder body = new StringBuilder();
            try (BufferedReader reader = new BufferedReader(
                    new InputStreamReader(connection.getInputStream(), StandardCharsets.UTF_8))) {
                String line;
                while ((line = reader.readLine()) != null && body.length() < 64 * 1024) body.append(line);
            }
            JsonObject root = JsonParser.parseString(body.toString()).getAsJsonObject();
            JsonArray array = root.getAsJsonArray("results");
            for (int i = 0; array != null && i < array.size(); i++) {
                places.add(array.get(i).getAsJsonObject());
            }
        } catch (Exception ignored) {
        } finally {
            if (connection != null) connection.disconnect();
        }
        return places;
    }

    private TextView label(String text, int sizeSp, int color) {
        TextView view = new TextView(this);
        view.setText(text);
        view.setTextSize(sizeSp);
        view.setTextColor(color);
        view.setTypeface(outfit);
        return view;
    }

    private Button button(String text, Runnable action) {
        return button(text, action, false);
    }

    private Button button(String text, Runnable action, boolean primary) {
        Button button = new Button(this);
        button.setText(text);
        button.setAllCaps(false);
        button.setTypeface(outfitBold);
        button.setTextSize(16);
        button.setGravity(Gravity.CENTER);
        button.setPadding(dp(22), 0, dp(22), 0);
        button.setTextColor(primary ? Color.rgb(24, 18, 6) : Color.WHITE);
        button.setBackground(buttonBackground(primary));
        button.setStateListAnimator(null);
        button.setOnClickListener(v -> action.run());
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, dp(52));
        params.bottomMargin = dp(10);
        button.setLayoutParams(params);
        return button;
    }

    private StateListDrawable buttonBackground(boolean primary) {
        StateListDrawable states = new StateListDrawable();
        states.addState(new int[]{android.R.attr.state_focused}, rounded(primary ? 0xFFF2B23A : 0xFF2B2E34, true));
        states.addState(new int[]{android.R.attr.state_pressed}, rounded(primary ? 0xFFD99B25 : 0xFF23262B, true));
        states.addState(new int[]{}, rounded(primary ? 0xFFE8A31A : 0xFF1E2025, false));
        return states;
    }

    private GradientDrawable rounded(int color, boolean focus) {
        GradientDrawable shape = new GradientDrawable();
        shape.setColor(color);
        shape.setCornerRadius(dp(12));
        if (focus) shape.setStroke(dp(2), 0xFFFFC85A);
        return shape;
    }

    private int dp(float value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    private static byte[] hex(String value) {
        int length = value.length();
        if ((length & 1) != 0) throw new IllegalArgumentException("hex");
        byte[] out = new byte[length / 2];
        for (int i = 0; i < length; i += 2) {
            out[i / 2] = (byte) Integer.parseInt(value.substring(i, i + 2), 16);
        }
        return out;
    }

    private static String hexEncode(byte[] bytes) {
        StringBuilder out = new StringBuilder(bytes.length * 2);
        for (byte b : bytes) out.append(String.format(Locale.ROOT, "%02x", b));
        return out.toString();
    }
}
