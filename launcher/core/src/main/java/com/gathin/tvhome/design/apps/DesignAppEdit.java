package com.gathin.tvhome.design.apps;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.util.List;

/**
 * Field-level, revision-friendly edits to an app-list or dock widget in a design document.
 * Only the authored {@code pinned}, {@code exclude}, {@code apps} and {@code showAll} fields
 * change; every other widget and property remains byte-for-byte data-equivalent.
 */
public final class DesignAppEdit {
    private DesignAppEdit() {}

    /** Returns the full document JSON, or null when the widget/type/surface is not found. */
    public static String apply(String document, String widgetId, boolean appList,
                               List<String> order, String removePackage) {
        if (document == null) return null;
        JsonElement parsed;
        try {
            parsed = JsonParser.parseString(document);
        } catch (RuntimeException invalid) {
            return null;
        }
        if (!parsed.isJsonObject()) return null;
        JsonObject root = parsed.getAsJsonObject();
        JsonElement surfaces = root.get("surfaces");
        if (surfaces == null || !surfaces.isJsonObject()) return null;
        for (String surface : new String[]{"home", "screensaver"}) {
            JsonElement widgets = surfaces.getAsJsonObject().get(surface);
            if (widgets == null || !widgets.isJsonObject()) continue;
            JsonElement list = widgets.getAsJsonObject().get("widgets");
            if (list == null || !list.isJsonArray()) continue;
            for (JsonElement item : list.getAsJsonArray()) {
                if (!item.isJsonObject()) continue;
                JsonObject widget = item.getAsJsonObject();
                String id = widget.has("id") && widget.get("id").isJsonPrimitive()
                        ? widget.get("id").getAsString() : "";
                String type = widget.has("type") && widget.get("type").isJsonPrimitive()
                        ? widget.get("type").getAsString() : "";
                if (!widgetId.equals(id) || !(appList ? "applist" : "dock").equals(type)) continue;
                JsonObject props = widget.has("props") && widget.get("props").isJsonObject()
                        ? widget.getAsJsonObject("props") : new JsonObject();
                widget.add("props", props);
                if (appList) {
                    JsonArray pinned = new JsonArray();
                    for (String pkg : order) pinned.add(pkg);
                    props.add("pinned", pinned);
                    if (removePackage != null && !removePackage.isEmpty()) {
                        JsonArray excluded = props.has("exclude") && props.get("exclude").isJsonArray()
                                ? props.getAsJsonArray("exclude") : new JsonArray();
                        boolean already = false;
                        for (JsonElement e : excluded) {
                            if (e.isJsonPrimitive() && removePackage.equals(e.getAsString())) already = true;
                        }
                        if (!already) excluded.add(removePackage);
                        props.add("exclude", excluded);
                    }
                } else {
                    JsonArray apps = new JsonArray();
                    for (String pkg : order) if (removePackage == null || !removePackage.equals(pkg)) apps.add(pkg);
                    props.add("apps", apps);
                    props.addProperty("showAll", false);
                }
                return root.toString();
            }
        }
        return null;
    }
}
