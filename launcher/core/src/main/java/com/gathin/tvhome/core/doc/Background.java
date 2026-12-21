package com.gathin.tvhome.core.doc;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.util.Map;

public record Background(String source, String fit, Double scrim, Map<String, JsonElement> extra) {
    JsonObject json() {
        JsonObject json = DocumentLoader.object(extra);
        json.addProperty("source", source);
        if (fit != null) json.addProperty("fit", fit);
        if (scrim != null) json.addProperty("scrim", scrim);
        return json;
    }
}
