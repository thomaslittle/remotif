package com.gathin.tvhome.design;

import android.graphics.Color;
import android.view.Gravity;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;

/**
 * Resolved {@code style} and {@code props} of one widget (docs/designs.md "Widget style").
 * Colors are ARGB ints, lengths device pixels. Prop helpers read {@code props} with defaults.
 */
public final class Style {
    public final DesignContext.Font font;
    public final DesignContext.Font font2;
    public final int color;
    public final int muted;
    public final int accent;
    /** 0 when transparent. */
    public final int background;
    public final int border;
    public final float borderWidth;
    public final float radius;
    public final float padding;
    /** Gravity.START / CENTER_HORIZONTAL / END. */
    public final int align;
    /** Gravity.TOP / CENTER_VERTICAL / BOTTOM. */
    public final int valign;
    public final float opacity;
    /** 0 when no shadow. */
    public final int shadow;

    private final Map<String, JsonElement> props;
    private final DesignContext ctx;

    public Style(WidgetNode node, DesignContext ctx) {
        this.ctx = ctx;
        Map<String, JsonElement> s = node.style();
        props = TvOptions.props(ctx.android(), node.typeName(), node.props());
        DesignContext.Font base = ctx.font(str(s, "font", "body"));
        float size = s.containsKey("size") ? ctx.px(num(s, "size", 0)) : base.sizePx;
        String textCase = s.containsKey("case") ? str(s, "case", "none") : base.textCase;
        font = new DesignContext.Font(base.typeface, size, base.tracking, base.lineHeight, textCase);
        font2 = ctx.font(str(s, "font2", "label"));
        color = ctx.color(str(s, "color", "text"), Color.WHITE);
        muted = ctx.color(str(s, "muted", "muted"), (color & 0x00FFFFFF) | 0x99000000);
        accent = ctx.color(str(s, "accent", "accent"), color);
        background = s.containsKey("background") ? ctx.color(str(s, "background", null), 0) : 0;
        border = s.containsKey("border") ? ctx.color(str(s, "border", null), 0) : 0;
        borderWidth = ctx.px(num(s, "borderWidth", 0));
        radius = ctx.px(radius(s.get("radius"), ctx));
        padding = ctx.px(num(s, "padding", 0));
        align = switch (str(s, "align", "start")) {
            case "center" -> Gravity.CENTER_HORIZONTAL;
            case "end" -> Gravity.END;
            default -> Gravity.START;
        };
        valign = switch (str(s, "valign", "top")) {
            case "center" -> Gravity.CENTER_VERTICAL;
            case "bottom" -> Gravity.BOTTOM;
            default -> Gravity.TOP;
        };
        opacity = (float) Math.max(0, Math.min(1, num(s, "opacity", 1)));
        shadow = s.containsKey("shadow") ? ctx.color(str(s, "shadow", null), 0) : 0;
    }

    private static double radius(JsonElement value, DesignContext ctx) {
        if (value == null || value.isJsonNull()) return 0;
        if (value.isJsonPrimitive() && value.getAsJsonPrimitive().isNumber()) return value.getAsDouble();
        JsonElement radii = ctx.document().theme().extra().get("radii");
        if (radii != null && radii.isJsonObject()) {
            JsonElement token = radii.getAsJsonObject().get(value.getAsString());
            if (token != null && token.isJsonPrimitive()) return token.getAsDouble();
        }
        return 0;
    }

    // ---- props --------------------------------------------------------------------------------

    /**
     * A per-widget location override ({@code props.location: {latitude, longitude, place, units}}),
     * else the design/TV place. An override is intentional and stays visible in the JSON.
     */
    public DesignContext.Place place() {
        JsonElement raw = props.get("location");
        if (raw != null && raw.isJsonObject()) {
            JsonObject o = raw.getAsJsonObject();
            try {
                double lat = o.has("latitude") ? o.get("latitude").getAsDouble() : Double.NaN;
                double lon = o.has("longitude") ? o.get("longitude").getAsDouble() : Double.NaN;
                if (Double.isFinite(lat) && Double.isFinite(lon)
                        && lat >= -90 && lat <= 90 && lon >= -180 && lon <= 180) {
                    String name = o.has("place") ? o.get("place").getAsString() : "";
                    String u = o.has("units") ? o.get("units").getAsString() : null;
                    String units = "celsius".equals(u) || "fahrenheit".equals(u) ? u
                            : (java.util.Locale.getDefault().getCountry().equals("US") ? "fahrenheit" : "celsius");
                    return new DesignContext.Place(lat, lon, name, units);
                }
            } catch (RuntimeException ignored) {
            }
        }
        return ctx.place();
    }

    public String prop(String name, String fallback) {
        return str(props, name, fallback);
    }

    public double prop(String name, double fallback) {
        return num(props, name, fallback);
    }

    public int prop(String name, int fallback) {
        return (int) Math.round(num(props, name, fallback));
    }

    public boolean prop(String name, boolean fallback) {
        JsonElement v = props.get(name);
        return v != null && v.isJsonPrimitive() && v.getAsJsonPrimitive().isBoolean() ? v.getAsBoolean() : fallback;
    }

    public List<String> props(String name) {
        JsonElement v = props.get(name);
        if (v == null || !v.isJsonArray()) return Collections.emptyList();
        List<String> out = new ArrayList<>();
        for (JsonElement item : (JsonArray) v) if (item.isJsonPrimitive()) out.add(item.getAsString());
        return out;
    }

    /** Resolves a color-token prop (e.g. shape {@code fill}). */
    public int propColor(String name, int fallback) {
        return ctx.color(prop(name, (String) null), fallback);
    }

    /** Resolves each entry of a list prop as a color token (e.g. {@code palette}, {@code duotone}). */
    public List<Integer> propColors(String name) {
        List<Integer> out = new ArrayList<>();
        for (String token : props(name)) out.add(ctx.color(token, Color.WHITE));
        return out;
    }

    public JsonObject raw() {
        JsonObject o = new JsonObject();
        props.forEach(o::add);
        return o;
    }

    static String str(Map<String, JsonElement> m, String key, String fallback) {
        JsonElement v = m.get(key);
        return v != null && v.isJsonPrimitive() ? v.getAsString() : fallback;
    }

    static double num(Map<String, JsonElement> m, String key, double fallback) {
        JsonElement v = m.get(key);
        if (v == null || !v.isJsonPrimitive()) return fallback;
        try {
            return v.getAsDouble();
        } catch (NumberFormatException e) {
            return fallback;
        }
    }
}
