package com.gathin.tvhome.core.doc;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.util.Map;

public record FontSpec(String family, Map<String, JsonElement> extra) {
    JsonObject json() {
        JsonObject json = DocumentLoader.object(extra);
        json.addProperty("family", family);
        return json;
    }
}
