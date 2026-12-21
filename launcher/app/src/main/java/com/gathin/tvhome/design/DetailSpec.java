package com.gathin.tvhome.design;

import android.graphics.Path;

import com.gathin.tvhome.core.doc.ThemeDocument;
import com.gathin.tvhome.core.doc.WidgetNode;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Locale;

/**
 * Widget detail windows (docs/designs.md "Detail windows"): the document's root {@code detail}
 * object ({@code enabled}, {@code widgets}, {@code window}, {@code transition}) plus each widget's
 * own {@code detail} ({@code kind}, {@code title}, {@code sections}, {@code open}) and {@code card}
 * ({@code outline}, {@code focus}) members. Every field has a default, so a design that says nothing
 * still opens themed windows from its own tokens with a calm {@code zoom}.
 */
public final class DetailSpec {
    /** Widget types that open a window when the design does not list its own. */
    static final List<String> DEFAULT_TYPES = Collections.unmodifiableList(Arrays.asList(
            "weather", "forecast", "radar", "sun", "moon", "calendar", "worldclock"));
    static final List<String> TRANSITIONS = Collections.unmodifiableList(Arrays.asList(
            "shatter", "fade", "zoom", "slide", "flip", "dissolve", "none"));
    /** Detail kinds: weather (Conditions), moon (Dial-A-Moon), calendar (Today) or generic (enlarged). */
    static final List<String> KINDS = Collections.unmodifiableList(Arrays.asList(
            "weather", "moon", "calendar", "generic"));
    static final List<String> WEATHER_SECTIONS = Collections.unmodifiableList(Arrays.asList(
            "now", "details", "hourly", "daily"));
    static final List<String> MOON_SECTIONS = Collections.unmodifiableList(Arrays.asList(
            "overview", "orbit", "orientation", "source"));
    static final List<String> CALENDAR_SECTIONS = Collections.unmodifiableList(Arrays.asList(
            "month", "agenda", "upcoming", "source"));

    final boolean enabled;
    /** Explicit widget ids, or null for {@link #DEFAULT_TYPES}. */
    final List<String> widgets;
    final Window window;
    final Transition transition;

    /** Window look; null colors and fonts fall back to the opened widget's own style. */
    static final class Window {
        /** Canvas units; null = the default box. */
        float x = 300, y = 150, w = 1320, h = 790;
        String shape = "rect";
        /** Horizontal shift of the bottom edge as a fraction of the height (parallelogram). */
        float slant = 0f;
        float radius = -1f;
        String background, border, accent, text, muted, tagColor, tagInk;
        float borderWidth = 2f;
        float padding = 44f;
        String font, font2, fontNum;
        /** plain (title text) | tag (a filled label like the design's own card tags). */
        String header = "plain";
        /** Accent rule along the top-left edge. */
        boolean accentBar = true;
        /** Resting 3-D pose of the window, degrees. */
        float tiltY = 0f, tiltX = 0f;
        float opacity = 0.94f;
    }

    static final class Transition {
        String type = "zoom";
        long durationMs = 560;
        long closeMs = -1;
        String easing = "cubic-out";
        String flash;
        long flashMs = 110;
        float flashOpacity = 0.85f;
        int shards = 64;
        float burst = 1f, spin = 1f, growth = 1.7f;
        float dolly = 0f, tilt = 0f;
        float dim = 0.5f, blur = 10f;
        /** back | card | left | right | top | bottom: where the window comes from. */
        String from = "card";
        /** Fraction of the timeline at which the window starts to arrive. */
        float windowAt = 0.15f;
        /** Window start scale for back/card arrivals. */
        float startScale = 0.6f;
        /** Window start rotation about Y for back/flip, degrees. */
        float startTilt = 0f;
    }

    private DetailSpec(boolean enabled, List<String> widgets, Window window, Transition transition) {
        this.enabled = enabled;
        this.widgets = widgets;
        this.window = window;
        this.transition = transition;
    }

    static DetailSpec of(ThemeDocument doc) {
        JsonElement raw = doc == null ? null : doc.extra().get("detail");
        JsonObject o = raw != null && raw.isJsonObject() ? raw.getAsJsonObject() : new JsonObject();
        Window w = new Window();
        JsonObject wo = obj(o, "window");
        JsonObject rect = obj(wo, "rect");
        w.x = (float) num(rect, "x", w.x);
        w.y = (float) num(rect, "y", w.y);
        w.w = (float) clamp(num(rect, "w", w.w), 320, 1920);
        w.h = (float) clamp(num(rect, "h", w.h), 240, 1080);
        w.shape = oneOf(str(wo, "shape", w.shape), "rect", "rect", "slant");
        w.slant = (float) clamp(num(wo, "slant", w.slant), -0.5, 0.5);
        w.radius = (float) clamp(num(wo, "radius", w.radius), -1, 120);
        w.background = str(wo, "background", null);
        w.border = str(wo, "border", null);
        w.accent = str(wo, "accent", null);
        w.text = str(wo, "text", null);
        w.muted = str(wo, "muted", null);
        w.tagColor = str(wo, "tagColor", null);
        w.tagInk = str(wo, "tagInk", null);
        w.borderWidth = (float) clamp(num(wo, "borderWidth", w.borderWidth), 0, 12);
        w.padding = (float) clamp(num(wo, "padding", w.padding), 8, 120);
        w.font = str(wo, "font", null);
        w.font2 = str(wo, "font2", null);
        w.fontNum = str(wo, "fontNum", null);
        w.header = oneOf(str(wo, "header", w.header), "plain", "plain", "tag", "none");
        w.accentBar = bool(wo, "accentBar", w.accentBar);
        w.tiltY = (float) clamp(num(wo, "tiltY", w.tiltY), -30, 30);
        w.tiltX = (float) clamp(num(wo, "tiltX", w.tiltX), -30, 30);
        w.opacity = (float) clamp(num(wo, "opacity", w.opacity), 0.3, 1);

        Transition t = new Transition();
        JsonObject to = obj(o, "transition");
        t.type = oneOf(str(to, "type", t.type), t.type, TRANSITIONS.toArray(new String[0]));
        boolean shatter = t.type.equals("shatter");
        if (shatter) {
            t.durationMs = 1100;
            t.from = "back";
            t.windowAt = 0.32f;
            t.dim = 0.62f;
            t.blur = 14f;
        }
        if (t.type.equals("slide")) t.from = "right";
        if (t.type.equals("flip")) t.startTilt = 75f;
        t.durationMs = (long) clamp(num(to, "durationMs", t.durationMs), 120, 3000);
        t.closeMs = (long) clamp(num(to, "closeMs", Math.round(t.durationMs * 0.7)), 100, 3000);
        t.easing = str(to, "easing", t.easing);
        t.flash = str(to, "flash", shatter ? "accent" : null);
        if ("none".equals(t.flash)) t.flash = null;
        t.flashMs = (long) clamp(num(to, "flashMs", t.flashMs), 0, 600);
        t.flashOpacity = (float) clamp(num(to, "flashOpacity", t.flashOpacity), 0, 1);
        t.shards = (int) clamp(num(to, "shards", t.shards), 8, 160);
        t.burst = (float) clamp(num(to, "burst", t.burst), 0, 3);
        t.spin = (float) clamp(num(to, "spin", t.spin), 0, 2);
        t.growth = (float) clamp(num(to, "shardGrowth", t.growth), 0, 4);
        JsonObject cam = obj(to, "camera");
        t.dolly = (float) clamp(num(cam, "dolly", t.dolly), 0, 0.5);
        t.tilt = (float) clamp(num(cam, "tilt", t.tilt), -30, 30);
        t.dim = (float) clamp(num(to, "dim", t.dim), 0, 1);
        t.blur = (float) clamp(num(to, "blur", t.blur), 0, 48);
        t.from = oneOf(str(to, "from", t.from), t.from, "back", "card", "left", "right", "top", "bottom");
        t.windowAt = (float) clamp(num(to, "windowAt", t.windowAt), 0, 0.9);
        t.startScale = (float) clamp(num(to, "startScale", t.from.equals("back") ? 0.35 : t.startScale), 0.05, 1.2);
        t.startTilt = (float) clamp(num(to, "startTilt", t.startTilt), -90, 90);
        if (bool(to, "enabled", true) == false) t.type = "none";

        List<String> ids = null;
        JsonElement list = o.get("widgets");
        if (list != null && list.isJsonArray()) {
            ids = new ArrayList<>();
            for (JsonElement e : (JsonArray) list) if (e.isJsonPrimitive()) ids.add(e.getAsString());
        }
        return new DetailSpec(bool(o, "enabled", true), ids, w, t);
    }

    /** Whether {@code node} opens a window: listed (or a default type), and not opted out. */
    boolean opens(WidgetNode node) {
        if (!enabled) return false;
        JsonObject own = member(node, "detail");
        if (own.has("open") && !bool(own, "open", true)) return false;
        if (widgets != null) return widgets.contains(node.id()) || node.typeName().equals("radar");
        return DEFAULT_TYPES.contains(node.typeName()) || bool(own, "open", false);
    }

    /** weather (the Conditions window) | moon (Dial-A-Moon) | generic (the widget itself, enlarged). */
    static String kind(WidgetNode node) {
        String declared = str(member(node, "detail"), "kind", null);
        if (declared != null && KINDS.contains(declared)) {
            // A native window only makes sense on the widget that owns its data. A canvas card
            // may opt into Today so an existing drawn calendar stays visually unchanged.
            if (declared.equals("moon") && !node.typeName().equals("moon")) return "generic";
            if (declared.equals("calendar")
                    && !node.typeName().equals("calendar")
                    && !node.typeName().equals("canvas")) return "generic";
            return declared;
        }
        return switch (node.typeName()) {
            case "weather", "forecast" -> "weather";
            case "moon" -> "moon";
            case "calendar" -> "calendar";
            default -> "generic";
        };
    }

    static String title(WidgetNode node) {
        String declared = str(member(node, "detail"), "title", null);
        if (declared != null) return declared;
        return switch (node.typeName()) {
            case "weather" -> "Conditions";
            case "forecast" -> "Forecast";
            case "radar" -> "Weather radar";
            case "sun" -> "Daylight";
            case "moon" -> "Moon";
            case "calendar" -> "Calendar";
            case "worldclock" -> "World clock";
            default -> node.id().substring(0, 1).toUpperCase(Locale.ROOT) + node.id().substring(1);
        };
    }

    static List<String> sections(WidgetNode node) {
        String kind = kind(node);
        List<String> allowed = switch (kind) {
            case "moon" -> MOON_SECTIONS;
            case "calendar" -> CALENDAR_SECTIONS;
            default -> WEATHER_SECTIONS;
        };
        JsonElement raw = member(node, "detail").get("sections");
        List<String> out = new ArrayList<>();
        if (raw != null && raw.isJsonArray()) {
            for (JsonElement e : (JsonArray) raw) {
                if (e.isJsonPrimitive() && allowed.contains(e.getAsString()) && !out.contains(e.getAsString())) {
                    out.add(e.getAsString());
                }
            }
        }
        if (!out.isEmpty()) return out;
        if (kind.equals("moon")) return MOON_SECTIONS;
        if (kind.equals("calendar")) return Arrays.asList("month", "agenda", "upcoming");
        return node.typeName().equals("forecast")
                ? Arrays.asList("daily", "hourly", "details")
                : Arrays.asList("now", "details", "hourly", "daily");
    }

    /**
     * The card's interactive outline in canvas units relative to the widget's rect, or null for its
     * rect. {@code card.focus} (the interactive part of a widget that paints several cards) wins,
     * else {@code card.outline} (the shape of a card the design paints elsewhere).
     */
    /** The authored card polygon scaled to a widget view, or null when it has none. */
    public static Path cardPath(WidgetNode node, float w, float h) {
        CardShape shape = cardShape(node);
        if (shape == null || node.rect() == null || node.rect().w() <= 0 || node.rect().h() <= 0) return null;
        float sx = w / node.rect().w(), sy = h / node.rect().h();
        Path path = new Path();
        float[] pts = shape.points();
        for (int i = 0; i < pts.length; i += 2) {
            float x = pts[i] * sx, y = pts[i + 1] * sy;
            if (i == 0) path.moveTo(x, y); else path.lineTo(x, y);
        }
        path.close();
        return path;
    }

    static float[] outline(WidgetNode node) {
        CardShape shape = cardShape(node);
        return shape == null ? null : shape.points();
    }

    /**
     * The card's shape and where it is painted. {@code card.focus} is a region of the widget's own
     * drawing, so focus may still grow it with its paint; {@code card.outline} is a card painted
     * elsewhere (often by another widget), so its ring must stay on that static card.
     */
    static CardShape cardShape(WidgetNode node) {
        JsonObject card = member(node, "card");
        float[] focus = points(card, "focus");
        if (focus != null) return new CardShape(focus, false);
        float[] outline = points(card, "outline");
        return outline == null ? null : new CardShape(outline, true);
    }

    record CardShape(float[] points, boolean paintedElsewhere) {}

    /** A card polygon: 3–16 [x, y] points, or null when absent or malformed. */
    private static float[] points(JsonObject card, String key) {
        JsonElement raw = card.get(key);
        if (raw == null || !raw.isJsonArray()) return null;
        JsonArray pts = raw.getAsJsonArray();
        if (pts.size() < 3 || pts.size() > 16) return null;
        float[] out = new float[pts.size() * 2];
        for (int i = 0; i < pts.size(); i++) {
            JsonElement p = pts.get(i);
            if (!p.isJsonArray() || p.getAsJsonArray().size() != 2) return null;
            try {
                out[i * 2] = p.getAsJsonArray().get(0).getAsFloat();
                out[i * 2 + 1] = p.getAsJsonArray().get(1).getAsFloat();
            } catch (RuntimeException e) {
                return null;
            }
        }
        return out;
    }

    // ---- json ---------------------------------------------------------------------------------

    static JsonObject member(WidgetNode node, String key) {
        JsonElement e = node.extra().get(key);
        return e != null && e.isJsonObject() ? e.getAsJsonObject() : new JsonObject();
    }

    private static JsonObject obj(JsonObject o, String key) {
        JsonElement e = o.get(key);
        return e != null && e.isJsonObject() ? e.getAsJsonObject() : new JsonObject();
    }

    static String str(JsonObject o, String key, String fallback) {
        JsonElement e = o.get(key);
        return e != null && e.isJsonPrimitive() ? e.getAsString() : fallback;
    }

    private static double num(JsonObject o, String key, double fallback) {
        JsonElement e = o.get(key);
        if (e == null || !e.isJsonPrimitive() || !e.getAsJsonPrimitive().isNumber()) return fallback;
        double d = e.getAsDouble();
        return Double.isFinite(d) ? d : fallback;
    }

    static boolean bool(JsonObject o, String key, boolean fallback) {
        JsonElement e = o.get(key);
        return e != null && e.isJsonPrimitive() && e.getAsJsonPrimitive().isBoolean() ? e.getAsBoolean() : fallback;
    }

    private static double clamp(double v, double min, double max) {
        return Math.max(min, Math.min(max, v));
    }

    private static String oneOf(String value, String fallback, String... allowed) {
        for (String a : allowed) if (a.equals(value)) return value;
        return fallback;
    }
}
