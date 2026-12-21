package com.gathin.tvhome.core.doc;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.util.Map;

public record Theme(Map<String, FontSpec> fonts, Map<String, String> colors, Map<String, JsonElement> extra) {
    /** Resolve only the colour namespace, preserving literal #RRGGBBAA values. */
    public String resolveColor(String value) {
        if (value.matches("#[0-9A-Fa-f]{8}")) return value;
        return colors.getOrDefault(value, "#FFFFFFFF");
    }

    /** Unknown font tokens use the schema's sans-serif fallback. */
    public String resolveFont(String value) {
        FontSpec font = fonts.get(value);
        return font == null ? "sans-serif" : font.family();
    }

    JsonObject json() {
        JsonObject json = DocumentLoader.object(extra);
        JsonObject fontJson = new JsonObject();
        fonts.forEach((name, font) -> fontJson.add(name, font.json()));
        json.add("fonts", fontJson);
        JsonObject colorJson = new JsonObject();
        colors.forEach(colorJson::addProperty);
        json.add("colors", colorJson);
        return json;
    }
}
