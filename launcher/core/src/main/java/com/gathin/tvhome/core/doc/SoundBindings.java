package com.gathin.tvhome.core.doc;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonPrimitive;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** Resolution shared by preload, playback and previews. Explicit null/none means silence. */
public final class SoundBindings {
    public static final List<String> EVENTS = List.of("focus", "select", "launch", "open", "close", "toggle");
    private SoundBindings() {}

    private static JsonObject object(JsonElement value) {
        return value != null && value.isJsonObject() ? value.getAsJsonObject() : null;
    }
    private static JsonObject scope(JsonObject sounds, String widget) {
        JsonObject widgets = sounds == null ? null : object(sounds.get("widgets"));
        return widgets == null || widget == null ? null : object(widgets.get(widget));
    }
    /** A newly scoped-only design preserves the old no-sounds policy: silent unless TV On. */
    public static Map<String, String> fallbacks(JsonObject sounds, boolean forceOn, Map<String, String> defaults) {
        JsonElement set = sounds == null ? null : sounds.get("set");
        boolean inherit = set != null && set.isJsonPrimitive() && "inherit".equals(set.getAsString());
        return inherit && !forceOn ? Map.of() : defaults;
    }
    public static boolean hasOverride(JsonObject sounds, String event, String widget) {
        JsonObject scope = scope(sounds, widget);
        return EVENTS.contains(event) && scope != null && scope.has(event);
    }
    public static JsonElement entry(JsonObject sounds, String event, String widget, Map<String, String> defaults) {
        if (!EVENTS.contains(event)) return new JsonPrimitive("none");
        if (hasOverride(sounds, event, widget)) return scope(sounds, widget).get(event);
        JsonObject events = sounds == null ? null : object(sounds.get("events"));
        if (events != null && events.has(event)) return events.get(event);
        JsonElement set = sounds == null ? null : sounds.get("set");
        boolean silent = set != null && set.isJsonPrimitive() && "none".equals(set.getAsString());
        return new JsonPrimitive(silent ? "none" : defaults.getOrDefault(event, "none"));
    }
    /** The event prefix is fixed; widget ids are opaque and may contain punctuation. */
    public static String key(String event, String widget) {
        return widget == null ? event : event + "@" + widget;
    }
    public static String event(String key) {
        int at = key.indexOf('@');
        return at < 0 ? key : key.substring(0, at);
    }
    /** Only explicit widget entries need separate samples; absent entries use the global key. */
    public static Map<String, JsonElement> entries(JsonObject sounds, Map<String, String> defaults) {
        Map<String, JsonElement> out = new LinkedHashMap<>();
        for (String event : EVENTS) out.put(event, entry(sounds, event, null, defaults));
        JsonObject widgets = sounds == null ? null : object(sounds.get("widgets"));
        if (widgets != null) for (var widget : widgets.entrySet()) {
            JsonObject scope = object(widget.getValue());
            if (scope != null) for (String event : EVENTS) {
                if (scope.has(event)) out.put(key(event, widget.getKey()), scope.get(event));
            }
        }
        return out;
    }
    /** A card's own open cue replaces the implicit global OK cue unless select is explicit too. */
    public static boolean suppressSelect(JsonObject sounds, String widget) {
        return hasOverride(sounds, "open", widget) && !hasOverride(sounds, "select", widget);
    }
}
