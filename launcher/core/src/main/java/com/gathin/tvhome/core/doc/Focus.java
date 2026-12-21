package com.gathin.tvhome.core.doc;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.util.List;
import java.util.Map;

/** @param rest Home opens with nothing focused; the first D-pad key focuses {@code initial} (or the last tile). */
public record Focus(String initial, List<Override> overrides, boolean rest, Map<String, JsonElement> extra) {
    JsonObject json() {
        JsonObject json = DocumentLoader.object(extra);
        json.addProperty("initial", initial);
        json.add("overrides", DocumentLoader.array(overrides, Override::json));
        if (rest) json.addProperty("rest", true);
        return json;
    }
}
