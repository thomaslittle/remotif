package com.gathin.tvhome.core.doc;

import com.gathin.tvhome.core.spec.Axis;
import com.gathin.tvhome.core.spec.WidgetSpec;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.util.Map;

/** A widget with explicitly parsed fields and lossless additional members. */
public final class WidgetNode {
    private final String id;
    private final String typeName;
    private final Rect rect;
    private final Map<String, JsonElement> props;
    private final Map<String, JsonElement> style;
    private final boolean focusable;
    private final boolean focusScope;
    private final Axis axis;
    private final boolean visible;
    private final boolean locked;
    private final int z;
    private final Map<String, JsonElement> extra;
    // Rect's public contract is a four-component record. Keep its unknown
    // members here, alongside the node that owns it, for lossless output.
    private final JsonObject rawRect;

    WidgetNode(String id, String typeName, Rect rect,
            Map<String, JsonElement> props, Map<String, JsonElement> style,
            boolean focusable, boolean focusScope, Axis axis, boolean visible,
            boolean locked, int z, Map<String, JsonElement> extra, JsonObject rawRect) {
        this.id = id;
        this.typeName = typeName;
        this.rect = rect;
        this.props = props;
        this.style = style;
        this.focusable = focusable;
        this.focusScope = focusScope;
        this.axis = axis;
        this.visible = visible;
        this.locked = locked;
        this.z = z;
        this.extra = extra;
        this.rawRect = rawRect;
    }

    public String id() { return id; }
    public String typeName() { return typeName; }
    public Rect rect() { return rect; }
    public Map<String, JsonElement> props() { return props; }
    public Map<String, JsonElement> style() { return style; }
    public boolean focusable() { return focusable; }
    public boolean focusScope() { return focusScope; }
    public Axis axis() { return axis; }
    public boolean visible() { return visible; }
    public boolean locked() { return locked; }
    public int z() { return z; }
    public Map<String, JsonElement> extra() { return extra; }

    /** An omitted rectangle uses the widget's spec minimum at the origin. */
    public Rect resolvedRect(Map<String, WidgetSpec> specs) {
        if (rect != null) return rect;
        WidgetSpec spec = specs.get(typeName);
        return new Rect(0, 0, spec == null ? 1 : spec.minWidth(), spec == null ? 1 : spec.minHeight());
    }

    JsonObject json() {
        JsonObject json = DocumentLoader.object(extra);
        json.addProperty("id", id);
        json.addProperty("type", typeName);
        if (rect != null) {
            JsonObject rectJson = rawRect.deepCopy();
            rectJson.addProperty("x", rect.x());
            rectJson.addProperty("y", rect.y());
            rectJson.addProperty("w", rect.w());
            rectJson.addProperty("h", rect.h());
            json.add("rect", rectJson);
        }
        json.add("props", DocumentLoader.object(props));
        json.add("style", DocumentLoader.object(style));
        json.addProperty("focusable", focusable);
        json.addProperty("focusScope", focusScope);
        if (axis != null) json.addProperty("axis", axis.wire());
        json.addProperty("visible", visible);
        json.addProperty("locked", locked);
        json.addProperty("z", z);
        return json;
    }
}
