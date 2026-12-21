package com.gathin.tvhome.core.doc;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.util.Map;

/** Direction stays a wire string so future directions survive a round trip. */
public record Override(String from, String dir, String to, Map<String, JsonElement> extra) {
    JsonObject json() {
        JsonObject json = DocumentLoader.object(extra);
        json.addProperty("from", from);
        json.addProperty("dir", dir);
        json.addProperty("to", to);
        return json;
    }
}
