package com.gathin.tvhome.core.doc;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.util.Map;

public record Source(String id, String typeName, Map<String, JsonElement> extra) {
    JsonObject json() {
        JsonObject json = DocumentLoader.object(extra);
        json.addProperty("id", id);
        json.addProperty("type", typeName);
        return json;
    }
}
