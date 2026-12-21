package com.gathin.tvhome.core.doc;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.util.List;
import java.util.Map;

public record Surface(Background background, List<WidgetNode> widgets, Map<String, JsonElement> extra) {
    JsonObject json() {
        JsonObject json = DocumentLoader.object(extra);
        if (background != null) json.add("background", background.json());
        json.add("widgets", DocumentLoader.array(widgets, WidgetNode::json));
        return json;
    }
}
