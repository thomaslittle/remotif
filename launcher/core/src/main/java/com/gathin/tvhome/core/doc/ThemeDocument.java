package com.gathin.tvhome.core.doc;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.util.List;
import java.util.Map;
import java.util.Optional;

public record ThemeDocument(
        int schemaVersion, Map<String, Surface> surfaces, Theme theme, Focus focus,
        List<Source> sources, Map<String, JsonElement> extra) {
    public Optional<Surface> surface(String name) {
        return Optional.ofNullable(surfaces.get(name));
    }

    /** Widgets retain document order; an undeclared surface has no widgets. */
    public List<WidgetNode> widgets(String surface) {
        return surface(surface).map(Surface::widgets).orElseGet(List::of);
    }

    public String toJson() {
        JsonObject json = DocumentLoader.object(extra);
        json.addProperty("schemaVersion", schemaVersion);
        JsonObject surfaceJson = new JsonObject();
        surfaces.forEach((name, surface) -> surfaceJson.add(name, surface.json()));
        json.add("surfaces", surfaceJson);
        json.add("theme", theme.json());
        json.add("focus", focus.json());
        json.add("sources", DocumentLoader.array(sources, Source::json));
        return json.toString();
    }
}
