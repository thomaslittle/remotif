package com.gathin.tvhome.design;

import android.content.Context;
import android.provider.Settings;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.google.gson.JsonPrimitive;

import java.util.LinkedHashMap;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * This TV's own data options for design widgets, set from the Remotif panel (or the desktop MCP
 * tools read_widget_options / preview_widget_options / apply_widget_options) and kept on the TV in
 * {@code Settings.Global remotif_tv_options} as one compact JSON object, so the desktop can read and
 * write them over ADB:
 * temperature units, 12/24-hour time, which news the headlines read (Google News or Hacker News), and whose public
 * GitHub activity a design's GitHub feed shows and how often it refreshes. Each one overrides the
 * design's own value only when set, so a design stays exactly as authored until the owner picks
 * something. Home re-renders when the setting changes ({@link #observe}); the screensaver reads
 * them each time it starts.
 */
public final class TvOptions {
    /** Settings.Global key: a compact JSON object of the keys below; absent keys keep the design's. */
    public static final String SETTING = "remotif_tv_options";
    public static final String UNITS = "units", CLOCK = "clock", NEWS = "news", NEWS_PLACE = "newsPlace", NAME = "name",
            GITHUB_USER = "githubUser", GITHUB_EVERY = "githubEvery", SOUNDS = "sounds", SOUND_VOLUME = "soundVolume",
            PERFORMANCE_HUD = "performanceHud";

    /** UI sounds: {@code design} follows the design's {@code sounds} (absent = off). */
    public static final String[] SOUNDS_VALUES = {"design", "on", "off"};
    public static final String[] PERFORMANCE_HUD_VALUES = {"off", "on"};
    /** Percent; 0 keeps the design's volume. */
    public static final int[] SOUND_VOLUME_VALUES = {0, 25, 50, 75, 100};

    /** {@code design} keeps the design's value. */
    public static final String[] UNIT_VALUES = {"design", "fahrenheit", "celsius"};
    public static final String[] CLOCK_VALUES = {"design", "12h", "24h"};
    /**
     * What {@code headlines} widgets read. Google News is its public RSS (Top stories, a section, or
     * local headlines for {@link #NEWS_PLACE} or the weather place); Hacker News is a story list.
     */
    public static final String[] NEWS_VALUES = {"design", "gnews-top", "gnews-nation", "gnews-world",
            "gnews-business", "gnews-technology", "gnews-science", "gnews-local",
            "hn-top", "hn-best", "hn-new", "hn-ask", "hn-show"};
    public static final String[] NEWS_LABELS = {"Design", "Google Top", "Google U.S.", "Google World",
            "Google Business", "Google Tech", "Google Science", "Google Local",
            "HN Top", "HN Best", "HN New", "Ask HN", "Show HN"};
    /** Seconds; 0 keeps the design's. The floor of 60 s is GitHub's own X-Poll-Interval for events. */
    public static final int[] GITHUB_EVERY_VALUES = {0, 60, 120, 300, 900};

    private static final Pattern GITHUB_USER_URL =
            Pattern.compile("^(https://api\\.github\\.com/users/)([^/?#]+)(/.*)?$");
    private static final Pattern VALID_USER = Pattern.compile("^[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})$");

    private static String cachedRaw;
    private static JsonObject cached = new JsonObject();

    private TvOptions() {
    }

    private static String raw(Context context) {
        return Settings.Global.getString(context.getContentResolver(), SETTING);
    }

    /** The stored object (empty when absent or unreadable); cached by the raw value. */
    private static synchronized JsonObject all(Context context) {
        String raw = raw(context);
        if (raw == null ? cachedRaw == null : raw.equals(cachedRaw)) return cached;
        JsonObject parsed = new JsonObject();
        if (raw != null) {
            try {
                JsonElement e = JsonParser.parseString(raw);
                if (e.isJsonObject()) parsed = e.getAsJsonObject();
            } catch (RuntimeException ignored) {
                // Unreadable reads as "every option keeps the design's value".
            }
        }
        cachedRaw = raw;
        cached = parsed;
        return parsed;
    }

    public static boolean has(Context context, String key) {
        JsonElement e = all(context).get(key);
        return e != null && e.isJsonPrimitive();
    }

    public static String get(Context context, String key, String fallback) {
        JsonElement e = all(context).get(key);
        return e != null && e.isJsonPrimitive() ? e.getAsString() : fallback;
    }

    public static int getInt(Context context, String key, int fallback) {
        JsonElement e = all(context).get(key);
        try {
            return e != null && e.isJsonPrimitive() ? e.getAsInt() : fallback;
        } catch (NumberFormatException ex) {
            return fallback;
        }
    }

    /**
     * The name the greeting adds ("Good morning, Thomas"), or null to keep the design's own
     * {@code name}. Android gives an ordinary app no access to the TV profile's name
     * (UserManager.getUserName needs a system permission), so it is typed in the panel or set
     * through MCP; an empty one leaves just the greeting.
     */
    public static String name(Context context) {
        return has(context, NAME) ? get(context, NAME, "").trim() : null;
    }

    private static boolean write(Context context, String key, JsonElement value) {
        JsonObject next = all(context).deepCopy();
        if (value == null) next.remove(key); else next.add(key, value);
        try {
            return Settings.Global.putString(context.getContentResolver(), SETTING, next.toString());
        } catch (SecurityException e) {
            // WRITE_SECURE_SETTINGS is granted by Remotif's reviewed setup; without it nothing changes.
            return false;
        }
    }

    /** "design" (or an empty GitHub user) removes the key so the design's value shows again. */
    public static boolean set(Context context, String key, String value) {
        boolean keep = value == null || value.equals("design") || (key.equals(GITHUB_USER) && value.isEmpty());
        return write(context, key, keep ? null : new JsonPrimitive(value));
    }

    public static boolean setInt(Context context, String key, int value) {
        return write(context, key, value <= 0 ? null : new JsonPrimitive(value));
    }

    /**
     * Changes whenever an option or the weather location changes; Home compares it to re-render
     * the same design with the new values.
     */
    public static String stamp(Context context) {
        String layout = Settings.Global.getString(context.getContentResolver(),
                com.gathin.tvhome.core.home.HomeLayout.SETTING);
        return raw(context) + "|" + layout;
    }

    public static android.database.ContentObserver observe(Context context, android.os.Handler handler, Runnable onChange) {
        android.database.ContentObserver observer = new android.database.ContentObserver(handler) {
            @Override
            public void onChange(boolean selfChange) {
                onChange.run();
            }
        };
        context.getContentResolver().registerContentObserver(Settings.Global.getUriFor(SETTING), false, observer);
        return observer;
    }

    public static boolean validGithubUser(String user) {
        return user != null && VALID_USER.matcher(user).matches();
    }

    /** Units for a place: the TV's choice when set, else what the place or design says. */
    public static String units(Context context, String placeUnits) {
        String u = get(context, UNITS, "design");
        return u.equals("fahrenheit") || u.equals("celsius") ? u : placeUnits;
    }

    /** Existing per-TV clock override, else the visible clock on this design surface. */
    public static String clockFormat(Context context,com.gathin.tvhome.core.doc.ThemeDocument document,String surface) {
        return com.gathin.tvhome.core.doc.ClockFormat.resolve(document,surface,get(context,CLOCK,"design"));
    }

    /** Google News public RSS in this TV's language and region; {@code path} is "" for Top stories. */
    public static String googleNewsUrl(String path) {
        java.util.Locale l = java.util.Locale.getDefault();
        String lang = l.getLanguage().isEmpty() ? "en" : l.getLanguage();
        String region = l.getCountry().isEmpty() ? "US" : l.getCountry();
        return "https://news.google.com/rss" + path + "?hl=" + lang + "-" + region + "&gl=" + region
                + "&ceid=" + region + ":" + lang;
    }

    private static String enc(String s) {
        try {
            return java.net.URLEncoder.encode(s, "UTF-8").replace("+", "%20");
        } catch (java.io.UnsupportedEncodingException e) {
            throw new IllegalStateException(e);
        }
    }

    /** {@code headlines} props for a {@link #NEWS_VALUES} choice, or null for the design's own. */
    private static Map<String, JsonElement> news(Context context, String choice, Map<String, JsonElement> props,
                                                 String localPlace) {
        Map<String, JsonElement> out = new LinkedHashMap<>(props);
        if (choice.startsWith("hn-")) {
            out.put("source", new JsonPrimitive("hackernews"));
            out.put("list", new JsonPrimitive(choice.substring(3)));
            out.remove("url");
            out.put("label", new JsonPrimitive(choice.equals("hn-ask") ? "ASK HN" : choice.equals("hn-show") ? "SHOW HN" : "HN"));
            return out;
        }
        if (!choice.startsWith("gnews-")) return null;
        String topic = choice.substring(6), url, label;
        if (topic.equals("top")) {
            url = googleNewsUrl("");
            label = "GOOGLE NEWS";
        } else if (topic.equals("local")) {
            if (localPlace == null || localPlace.isEmpty()) return null;
            url = googleNewsUrl("/headlines/section/geo/" + enc(localPlace));
            label = "LOCAL";
        } else {
            url = googleNewsUrl("/headlines/section/topic/" + topic.toUpperCase(java.util.Locale.ROOT));
            label = switch (topic) {
                case "nation" -> "U.S.";
                case "technology" -> "TECH";
                default -> topic.toUpperCase(java.util.Locale.ROOT);
            };
        }
        out.put("source", new JsonPrimitive("rss"));
        out.put("url", new JsonPrimitive(url));
        out.put("label", new JsonPrimitive(label));
        return out;
    }

    /** Local news place: the one set in the panel, else the weather location's name. */
    public static String localPlace(Context context) {
        String place = get(context, NEWS_PLACE, "").trim();
        if (!place.isEmpty()) return place;
        com.gathin.tvhome.core.home.HomeLayout layout = com.gathin.tvhome.core.home.HomeLayout.decode(
                android.provider.Settings.Global.getString(context.getContentResolver(),
                        com.gathin.tvhome.core.home.HomeLayout.SETTING));
        return layout != null && layout.weather != null && layout.weather.enabled ? layout.weather.place : "";
    }

    /**
     * A widget's props with this TV's options applied: {@code format} on clocks and the sun, and
     * for canvas data feeds on {@code api.github.com/users/<user>/…} the user and refresh interval.
     */
    public static Map<String, JsonElement> props(Context context, String type, Map<String, JsonElement> props) {
        if (props == null) return null;
        switch (type == null ? "" : type) {
            case "clock", "sun", "worldclock" -> {
                String clock = get(context, CLOCK, "design");
                if (!clock.equals("12h") && !clock.equals("24h")) return props;
                Map<String, JsonElement> out = new LinkedHashMap<>(props);
                out.put("format", new JsonPrimitive(clock));
                return out;
            }
            case "greeting" -> {
                String name = name(context);
                if (name == null) return props;
                Map<String, JsonElement> out = new LinkedHashMap<>(props);
                out.put("name", new JsonPrimitive(name));
                return out;
            }
            case "headlines" -> {
                String choice = get(context, NEWS, "design");
                if (choice.equals("design")) return props;
                Map<String, JsonElement> out = news(context, choice, props, localPlace(context));
                return out == null ? props : out;
            }
            case "canvas" -> {
                JsonElement data = props.get("data");
                if (data == null || !data.isJsonObject()) return props;
                String user = get(context, GITHUB_USER, "");
                int every = getInt(context, GITHUB_EVERY, 0);
                if (!validGithubUser(user) && every <= 0) return props;
                JsonObject next = data.getAsJsonObject().deepCopy();
                boolean changed = false;
                for (Map.Entry<String, JsonElement> e : next.entrySet()) {
                    if (!e.getValue().isJsonObject()) continue;
                    JsonObject d = e.getValue().getAsJsonObject();
                    JsonElement url = d.get("url");
                    if (url == null || !url.isJsonPrimitive()) continue;
                    Matcher m = GITHUB_USER_URL.matcher(url.getAsString());
                    if (!m.matches()) continue;
                    if (validGithubUser(user)) {
                        d.addProperty("url", m.group(1) + user + (m.group(3) == null ? "" : m.group(3)));
                    }
                    if (every > 0) d.addProperty("every", every);
                    changed = true;
                }
                if (!changed) return props;
                Map<String, JsonElement> out = new LinkedHashMap<>(props);
                out.put("data", next);
                return out;
            }
            default -> {
                return props;
            }
        }
    }
}
