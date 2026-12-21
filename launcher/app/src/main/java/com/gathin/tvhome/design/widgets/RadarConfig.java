package com.gathin.tvhome.design.widgets;

import com.gathin.tvhome.design.Style;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;

import java.util.LinkedHashSet;
import java.util.Set;

/** Reads the schema-configurable radar props while keeping {@link LibreWxr} free of Android types. */
final class RadarConfig {
    private RadarConfig() {}

    static LibreWxr.Config from(Style style) {
        if (style == null) return LibreWxr.Config.defaults();
        JsonObject raw = style.raw();
        JsonElement overlays = raw.get("overlays");
        Set<String> values = new LinkedHashSet<>();
        if (overlays != null) {
            // An explicit empty array hides every overlay; an absent prop keeps the defaults.
            if (overlays.isJsonArray()) {
                for (String item : style.props("overlays")) {
                    if ("cells".equals(item) || "lightning".equals(item) || "alerts".equals(item)) values.add(item);
                }
            } else {
                values.addAll(LibreWxr.Config.defaults().overlays);
            }
        } else {
            values.addAll(LibreWxr.Config.defaults().overlays);
        }
        String basemap = style.prop("basemap", "dark");
        int seconds = style.prop("timelineSeconds", 1);
        return new LibreWxr.Config(values, basemap, seconds);
    }
}
