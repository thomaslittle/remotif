package com.gathin.tvhome.core.home;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;
import java.util.HashSet;

/**
 * Optional Home layout stored by the desktop app in the global setting {@code remotif_home}.
 * Absent or invalid values leave the launcher on its compiled config.xml defaults.
 */
public final class HomeLayout {
    public static final String SETTING = "remotif_home";
    private static final Set<String> KEYS = Set.of(
            "dock", "homeColor", "backdropSource", "backdropColor", "showQuote", "quote", "quoteBy",
            "showClock", "cards", "weather");
    private static final Set<String> BACKDROPS = Set.of("nasa", "urls", "feed", "folder", "solid", "image");

    public final List<String> dock;
    public final String homeColor;
    public final String backdropSource;
    public final String backdropColor;
    public final Boolean showQuote;
    public final String quote;
    public final String quoteBy;
    public final Boolean showClock;
    public final List<Card> cards;
    public final Weather weather;

    /** Optional runtime weather override; absent values retain config.xml defaults. */
    public static final class Weather {
        public final boolean enabled;
        public final double latitude, longitude;
        public final String place, units;

        private Weather(boolean enabled, double latitude, double longitude, String place, String units) {
            this.enabled = enabled;
            this.latitude = latitude;
            this.longitude = longitude;
            this.place = place;
            this.units = units;
        }
    }

    /** Bounded static content, separate from theme-document widget nodes. */
    public static final class Card {
        public final String id, title, text, background, color;

        private Card(String id, String title, String text, String background, String color) {
            this.id = id;
            this.title = title;
            this.text = text;
            this.background = background;
            this.color = color;
        }
    }

    private HomeLayout(List<String> dock, String homeColor, String backdropSource, String backdropColor,
            Boolean showQuote, String quote, String quoteBy, Boolean showClock, List<Card> cards, Weather weather) {
        this.dock = dock;
        this.homeColor = homeColor;
        this.backdropSource = backdropSource;
        this.backdropColor = backdropColor;
        this.showQuote = showQuote;
        this.quote = quote;
        this.quoteBy = quoteBy;
        this.showClock = showClock;
        this.cards = cards;
        this.weather = weather;
    }

    /** Hex-encoded compact JSON, or null when the setting is missing or not safe to apply. */
    public static HomeLayout decode(String stored) {
        if (stored == null) return null;
        String trimmed = stored.trim();
        if (trimmed.isEmpty() || trimmed.equals("null")) return null;
        try {
            byte[] bytes = hex(trimmed);
            return parse(new String(bytes, StandardCharsets.UTF_8));
        } catch (RuntimeException error) {
            return null;
        }
    }

    public static HomeLayout parse(String json) {
        JsonObject object = JsonParser.parseString(json).getAsJsonObject();
        for (String key : object.keySet()) {
            if (!KEYS.contains(key)) throw new IllegalArgumentException(key);
        }
        List<String> dock = null;
        if (object.has("dock")) {
            JsonArray array = object.getAsJsonArray("dock");
            if (array.isEmpty() || array.size() > 8) throw new IllegalArgumentException("dock");
            dock = new ArrayList<>();
            for (JsonElement item : array) {
                String pkg = string(item, "dock");
                if (pkg.length() > 200 || !pkg.matches("[a-zA-Z][a-zA-Z0-9_]*(\\.[a-zA-Z][a-zA-Z0-9_]*)+")) {
                    throw new IllegalArgumentException("dock");
                }
                dock.add(pkg);
            }
        }
        return new HomeLayout(
                dock,
                color(object, "homeColor", false),
                backdrop(object),
                color(object, "backdropColor", true),
                bool(object, "showQuote"),
                text(object, "quote", 80),
                text(object, "quoteBy", 40),
                bool(object, "showClock"),
                cards(object),
                weather(object));
    }

    private static Weather weather(JsonObject object) {
        if (!object.has("weather")) return null;
        JsonObject value = object.getAsJsonObject("weather");
        Set<String> keys = Set.of("enabled", "latitude", "longitude", "place", "units");
        for (String key : value.keySet()) if (!keys.contains(key)) throw new IllegalArgumentException(key);
        Boolean enabled = bool(value, "enabled");
        double latitude = number(value, "latitude");
        double longitude = number(value, "longitude");
        String place = text(value, "place", 60);
        String units = string(value.get("units"), "units");
        if (enabled == null || !Double.isFinite(latitude) || latitude < -90 || latitude > 90
                || !Double.isFinite(longitude) || longitude < -180 || longitude > 180
                || place == null || place.trim().isEmpty()
                || !(units.equals("celsius") || units.equals("fahrenheit"))) {
            throw new IllegalArgumentException("weather");
        }
        return new Weather(enabled, latitude, longitude, place, units);
    }

    private static double number(JsonObject object, String key) {
        if (!object.has(key) || !object.get(key).isJsonPrimitive()
                || !object.getAsJsonPrimitive(key).isNumber()) throw new IllegalArgumentException(key);
        return object.get(key).getAsDouble();
    }

    private static List<Card> cards(JsonObject object) {
        if (!object.has("cards")) return null;
        JsonArray array = object.getAsJsonArray("cards");
        if (array.size() > 3) throw new IllegalArgumentException("cards");
        List<Card> cards = new ArrayList<>();
        Set<String> ids = new HashSet<>();
        Set<String> keys = Set.of("id", "title", "text", "background", "color");
        for (JsonElement item : array) {
            JsonObject card = item.getAsJsonObject();
            for (String key : card.keySet()) {
                if (!keys.contains(key)) throw new IllegalArgumentException(key);
            }
            String id = text(card, "id", 40);
            String title = text(card, "title", 40);
            String body = text(card, "text", 160);
            if (id == null || !id.matches("[a-z][a-z0-9]*(-[a-z0-9]+)*") || !ids.add(id)
                    || title == null || body == null) throw new IllegalArgumentException("cards");
            cards.add(new Card(id, title, body, color(card, "background", false), color(card, "color", false)));
        }
        return cards;
    }

    private static String backdrop(JsonObject object) {
        if (!object.has("backdropSource")) return null;
        String source = string(object.get("backdropSource"), "backdropSource");
        if (!BACKDROPS.contains(source)) throw new IllegalArgumentException("backdropSource");
        return source;
    }

    private static String color(JsonObject object, String key, boolean alpha) {
        if (!object.has(key)) return null;
        String value = string(object.get(key), key);
        String pattern = alpha ? "#[0-9A-Fa-f]{6}([0-9A-Fa-f]{2})?" : "#[0-9A-Fa-f]{6}";
        if (!value.matches(pattern)) throw new IllegalArgumentException(key);
        return value;
    }

    private static Boolean bool(JsonObject object, String key) {
        if (!object.has(key)) return null;
        JsonElement value = object.get(key);
        if (!value.isJsonPrimitive() || !value.getAsJsonPrimitive().isBoolean()) {
            throw new IllegalArgumentException(key);
        }
        return value.getAsBoolean();
    }

    private static String text(JsonObject object, String key, int max) {
        if (!object.has(key)) return null;
        String value = string(object.get(key), key);
        if (value.length() > max || value.chars().anyMatch(Character::isISOControl)) {
            throw new IllegalArgumentException(key);
        }
        return value;
    }

    private static String string(JsonElement value, String key) {
        if (!value.isJsonPrimitive() || !value.getAsJsonPrimitive().isString()) {
            throw new IllegalArgumentException(key);
        }
        return value.getAsString();
    }

    private static byte[] hex(String value) {
        if ((value.length() & 1) == 1 || !value.matches("[0-9a-fA-F]+")) {
            throw new IllegalArgumentException("hex");
        }
        byte[] out = new byte[value.length() / 2];
        for (int i = 0; i < out.length; i++) {
            out[i] = (byte) Integer.parseInt(value.substring(i * 2, i * 2 + 2), 16);
        }
        return out;
    }
}
