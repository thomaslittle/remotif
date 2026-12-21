package com.gathin.tvhome.core.doc;

import com.google.gson.JsonElement;

/** Resolves the same TV override and authored clock used by design widgets; no separate setting. */
public final class ClockFormat {
    private ClockFormat() {}
    public static String resolve(ThemeDocument document,String surface,String option) {
        if (valid(option)) return option;
        if (document == null) return "24h";
        String authored=onSurface(document,surface);
        if (authored == null && !"home".equals(surface)) authored=onSurface(document,"home");
        return authored == null ? "24h" : authored;
    }
    private static String onSurface(ThemeDocument document,String surface) {
        for (WidgetNode node:document.widgets(surface)) {
            if (!node.visible() || !"clock".equals(node.typeName())) continue;
            JsonElement value=node.props().get("format");
            String format=value!=null && value.isJsonPrimitive()?value.getAsString():"24h";
            return valid(format)?format:"24h";
        }
        return null;
    }
    private static boolean valid(String value) {return "12h".equals(value)||"24h".equals(value);}
}
