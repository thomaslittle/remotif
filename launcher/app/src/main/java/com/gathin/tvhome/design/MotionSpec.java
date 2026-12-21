package com.gathin.tvhome.design;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;

/**
 * Resolved motion for one surface (docs/designs.md "Motion"): {@code theme.motion}, overridden
 * field by field by the surface's own {@code motion}. Plain Java (Gson only) so it is JVM-tested.
 */
public final class MotionSpec {

    public static final class EntranceSpec {
        public final String type;
        public final long durationMs, staggerMs, delayMs;

        EntranceSpec(String type, long durationMs, long staggerMs, long delayMs) {
            this.type = type;
            this.durationMs = durationMs;
            this.staggerMs = staggerMs;
            this.delayMs = delayMs;
        }
    }

    public static final class FocusSpec {
        public final String type;
        public final float scale;
        /** Color token or literal; null means the theme {@code accent}. */
        public final String color;
        public final long durationMs;
        /** {@code glow}: bloom reach as a multiple of the tile-scaled default (0.25-3). */
        public final float glowSize;
        /** {@code glow}: bloom opacity at full focus (0-1). */
        public final float glowStrength;
        /** {@code console}: canvas units the focused tile rises. */
        public final float lift;
        /** {@code console}: border width and the clear gap between tile and border, in canvas units. */
        public final float borderWidth, borderGap;
        /** {@code console}: border corner rounding in canvas units (0 keeps the tile's corners). */
        public final float borderRadius;
        /** {@code console}: border colour token or literal; null means {@link #color}. */
        public final String borderColor;
        /** {@code console}: tight drop shadow blur in canvas units, and its opacity (0-1). */
        public final float shadowSize, shadowOpacity;
        /** {@code console}: a soft light band that sweeps across the focused tile. */
        public final boolean sheen;
        /** {@code loop}: time between sweep starts. */
        public final long sheenPeriodMs;
        public final float sheenIntensity;
        /** {@code once} (each time a tile gains focus) or {@code loop} (every {@link #sheenPeriodMs}). */
        public final String sheenRepeat;
        /** One sweep's travel time and the wait after focus before it starts. */
        public final long sheenDurationMs, sheenDelayMs;
        /** linear, ease-in, ease-out, ease-in-out, cubic-out or expo-out. */
        public final String sheenEasing;
        /** Band width as a fraction of the tile's width; feather 0 (hard edge) to 1 (all falloff); tilt in degrees. */
        public final float sheenWidth, sheenSoftness, sheenAngle;

        FocusSpec(String type, float scale, String color, long durationMs, float glowSize, float glowStrength,
                  float lift, float borderWidth, float borderGap, float borderRadius, String borderColor,
                  float shadowSize, float shadowOpacity, boolean sheen, long sheenPeriodMs, float sheenIntensity,
                  String sheenRepeat, long sheenDurationMs, long sheenDelayMs, String sheenEasing,
                  float sheenWidth, float sheenSoftness, float sheenAngle) {
            this.type = type;
            this.scale = scale;
            this.color = color;
            this.durationMs = durationMs;
            this.glowSize = glowSize;
            this.glowStrength = glowStrength;
            this.lift = lift;
            this.borderWidth = borderWidth;
            this.borderGap = borderGap;
            this.borderRadius = borderRadius;
            this.borderColor = borderColor;
            this.shadowSize = shadowSize;
            this.shadowOpacity = shadowOpacity;
            this.sheen = sheen;
            this.sheenPeriodMs = sheenPeriodMs;
            this.sheenIntensity = sheenIntensity;
            this.sheenRepeat = sheenRepeat;
            this.sheenDurationMs = sheenDurationMs;
            this.sheenDelayMs = sheenDelayMs;
            this.sheenEasing = sheenEasing;
            this.sheenWidth = sheenWidth;
            this.sheenSoftness = sheenSoftness;
            this.sheenAngle = sheenAngle;
        }
    }

    public static final class AmbientSpec {
        public final String type;
        public final float speed, intensity;
        public final List<String> colors;
        public final String overlay;
        public final float overlayIntensity;

        AmbientSpec(String type, float speed, float intensity, List<String> colors, String overlay,
                float overlayIntensity) {
            this.type = type;
            this.speed = speed;
            this.intensity = intensity;
            this.colors = colors;
            this.overlay = overlay;
            this.overlayIntensity = overlayIntensity;
        }
    }

    /**
     * {@code motion.launch}: the stinger played when an app is opened from Home. {@code none}
     * (default) launches immediately; {@code iris} expands a disc of light from the tile;
     * {@code zoom} lifts the tile while the screen dims. The app starts at about 70% of it.
     */
    public static final class LaunchSpec {
        public final String type;
        public final long durationMs;
        /** Color token or literal; null means the theme {@code accent}. */
        public final String color;
        /** Reveal the bundled Remotif mark at the centre of an iris. */
        public final boolean mark;

        LaunchSpec(String type, long durationMs, String color, boolean mark) {
            this.type = type;
            this.durationMs = durationMs;
            this.color = color;
            this.mark = mark;
        }
    }

    /** A widget's own {@code motion} member. Null fields defer to the surface. */
    public static final class WidgetMotion {
        public final String entrance;
        public final Long durationMs;
        public final long delayMs;
        public final String loop;

        WidgetMotion(String entrance, Long durationMs, long delayMs, String loop) {
            this.entrance = entrance;
            this.durationMs = durationMs;
            this.delayMs = delayMs;
            this.loop = loop;
        }
    }

    public static final WidgetMotion NO_WIDGET_MOTION = new WidgetMotion(null, null, 0, "none");

    public final EntranceSpec entrance;
    public final FocusSpec focus;
    public final AmbientSpec ambient;
    public final LaunchSpec launch;

    private MotionSpec(EntranceSpec entrance, FocusSpec focus, AmbientSpec ambient, LaunchSpec launch) {
        this.entrance = entrance;
        this.focus = focus;
        this.ambient = ambient;
        this.launch = launch;
    }

    /** Theme motion with the surface's motion layered on top; either may be null. */
    public static MotionSpec resolve(JsonElement themeMotion, JsonElement surfaceMotion) {
        JsonObject e = merged(themeMotion, surfaceMotion, "entrance");
        JsonObject f = merged(themeMotion, surfaceMotion, "focus");
        JsonObject a = merged(themeMotion, surfaceMotion, "ambient");
        JsonObject l = merged(themeMotion, surfaceMotion, "launch");
        EntranceSpec entrance = new EntranceSpec(
                word(e, "type", "fade"),
                clamp(num(e, "durationMs", 600), 0, 10_000),
                clamp(num(e, "staggerMs", 60), 0, 2_000),
                clamp(num(e, "delayMs", 0), 0, 10_000));
        String focusType = word(f, "type", "lift");
        boolean console = focusType.equals("console");
        FocusSpec focus = new FocusSpec(
                focusType,
                (float) Math.max(1, Math.min(1.4, num(f, "scale", 1.08))),
                text(f, "color"),
                clamp(num(f, "durationMs", 200), 0, 2_000),
                (float) Math.max(0, Math.min(3, num(f, "glowSize", 1))),
                (float) Math.max(0, Math.min(1, num(f, "glowStrength", console ? 0 : 0.62))),
                (float) Math.max(0, Math.min(40, num(f, "lift", 6))),
                (float) Math.max(0.5, Math.min(16, num(f, "borderWidth", 3))),
                (float) Math.max(0, Math.min(24, num(f, "borderGap", 0))),
                (float) Math.max(0, Math.min(60, num(f, "borderRadius", 0))),
                text(f, "borderColor"),
                (float) Math.max(0, Math.min(80, num(f, "shadowSize", 18))),
                (float) Math.max(0, Math.min(1, num(f, "shadowOpacity", 0.5))),
                bool(f, "sheen", true),
                clamp(num(f, "sheenPeriodMs", 4200), 1_500, 20_000),
                (float) Math.max(0, Math.min(1, num(f, "sheenIntensity", 0.16))),
                oneOf(word(f, "sheenRepeat", "once"), "once", "once", "loop"),
                clamp(num(f, "sheenDurationMs", 550), 120, 5_000),
                clamp(num(f, "sheenDelayMs", 0), 0, 2_000),
                oneOf(word(f, "sheenEasing", "ease-out"), "ease-out",
                        "linear", "ease-in", "ease-out", "ease-in-out", "cubic-out", "expo-out"),
                (float) Math.max(0.1, Math.min(1.5, num(f, "sheenWidth", 0.5))),
                (float) Math.max(0, Math.min(1, num(f, "sheenSoftness", 0.85))),
                (float) Math.max(-60, Math.min(60, num(f, "sheenAngle", 20))));
        AmbientSpec ambient = new AmbientSpec(
                word(a, "type", "none"),
                (float) Math.max(0.05, Math.min(5, num(a, "speed", 1))),
                (float) Math.max(0, Math.min(1, num(a, "intensity", 0.6))),
                list(a, "colors"),
                word(a, "overlay", "none"),
                (float) Math.max(0, Math.min(1, num(a, "overlayIntensity", 0.3))));
        String launchType = word(l, "type", "none");
        if (!launchType.equals("iris") && !launchType.equals("zoom") && !launchType.equals("shatter")) launchType = "none";
        LaunchSpec launch = new LaunchSpec(launchType, clamp(num(l, "durationMs", 420), 200, 900),
                text(l, "color"), l != null && l.has("mark") && l.get("mark").isJsonPrimitive()
                        && l.get("mark").getAsBoolean());
        return new MotionSpec(entrance, focus, ambient, launch);
    }

    private static String oneOf(String value, String fallback, String... allowed) {
        for (String a : allowed) if (a.equals(value)) return value;
        return fallback;
    }

    /**
     * {@code "motion": {"entrance": "flap", "delayMs": 300, "loop": "spin"}}. The entrance may also
     * be an object with {@code type} and {@code durationMs}.
     */
    public static WidgetMotion widget(JsonElement value) {
        if (value == null || !value.isJsonObject()) return NO_WIDGET_MOTION;
        JsonObject o = value.getAsJsonObject();
        String entrance = null;
        Long duration = null;
        JsonElement raw = o.get("entrance");
        if (raw != null && raw.isJsonPrimitive()) {
            entrance = raw.getAsString().toLowerCase(Locale.ROOT);
        } else if (raw != null && raw.isJsonObject()) {
            entrance = word(raw.getAsJsonObject(), "type", null);
            if (raw.getAsJsonObject().has("durationMs")) {
                duration = clamp(num(raw.getAsJsonObject(), "durationMs", 600), 0, 10_000);
            }
        }
        if (o.has("durationMs")) duration = clamp(num(o, "durationMs", 600), 0, 10_000);
        return new WidgetMotion(entrance, duration, clamp(num(o, "delayMs", 0), 0, 10_000),
                word(o, "loop", "none"));
    }

    /**
     * Indices of {@code rects} ({x, y, ...}) in reading order: by y, then x, then document order.
     * Entrances stagger in this order.
     */
    public static List<Integer> readingOrder(List<int[]> rects) {
        List<Integer> order = new ArrayList<>();
        for (int i = 0; i < rects.size(); i++) order.add(i);
        Collections.sort(order, (a, b) -> {
            int[] ra = rects.get(a), rb = rects.get(b);
            if (ra[1] != rb[1]) return Integer.compare(ra[1], rb[1]);
            if (ra[0] != rb[0]) return Integer.compare(ra[0], rb[0]);
            return Integer.compare(a, b);
        });
        return order;
    }

    // ---- json helpers -------------------------------------------------------------------------

    private static JsonObject merged(JsonElement theme, JsonElement surface, String key) {
        JsonObject out = new JsonObject();
        for (JsonElement layer : new JsonElement[]{theme, surface}) {
            if (layer == null || !layer.isJsonObject()) continue;
            JsonElement part = layer.getAsJsonObject().get(key);
            if (part == null || !part.isJsonObject()) continue;
            part.getAsJsonObject().entrySet().forEach(entry -> out.add(entry.getKey(), entry.getValue()));
        }
        return out;
    }

    private static String word(JsonObject o, String key, String fallback) {
        String value = text(o, key);
        return value == null ? fallback : value.toLowerCase(Locale.ROOT);
    }

    private static String text(JsonObject o, String key) {
        JsonElement v = o.get(key);
        if (v == null || !v.isJsonPrimitive()) return null;
        String s = v.getAsString().trim();
        return s.isEmpty() ? null : s;
    }

    private static boolean bool(JsonObject o, String key, boolean fallback) {
        JsonElement v = o.get(key);
        if (v == null || !v.isJsonPrimitive() || !v.getAsJsonPrimitive().isBoolean()) return fallback;
        return v.getAsBoolean();
    }

    private static double num(JsonObject o, String key, double fallback) {
        JsonElement v = o.get(key);
        if (v == null || !v.isJsonPrimitive() || !v.getAsJsonPrimitive().isNumber()) return fallback;
        double d = v.getAsDouble();
        return Double.isFinite(d) ? d : fallback;
    }

    private static long clamp(double value, long min, long max) {
        return Math.max(min, Math.min(max, Math.round(value)));
    }

    private static List<String> list(JsonObject o, String key) {
        JsonElement v = o.get(key);
        if (v == null || !v.isJsonArray()) return Collections.emptyList();
        List<String> out = new ArrayList<>();
        for (JsonElement item : (JsonArray) v) if (item.isJsonPrimitive()) out.add(item.getAsString());
        return Collections.unmodifiableList(out);
    }
}
