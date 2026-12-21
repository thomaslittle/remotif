package com.gathin.tvhome.design.shader;

import android.content.ContentResolver;
import android.content.Context;
import android.provider.Settings;

import com.gathin.tvhome.core.doc.ThemeDocument;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;

/**
 * A design's optional root {@code "shader"} object. It is preserved as an unknown root member
 * by both document loaders, so it adds no widget or source contract; the Android launcher
 * renders it (docs/designs.md "Shader backgrounds").
 *
 * <pre>{@code
 * "shader": { "name": "glitch", "speed": 0.55, "softness": 0.42,
 *             "deformation": 0.55, "intensity": 0.9,
 *             "colors": ["#0D3A4A", "#2C96A4", "#34102E", "#8E2A58", "#BFF8FF"],
 *             "glitch": { "enabled": true, "intensity": 0.35, "intervalMs": 9000,
 *                         "burstMs": 180 } }
 * }</pre>
 *
 * <p>{@code name} is {@code blob} (the animated base layer) or {@code glitch} (the same base
 * layer with the shaders.com Glitch filter over it). {@code glitch.enabled} turns the filter on
 * for a {@code blob} design too. Unknown names disable the layer so the declared background
 * shows. {@code remotif_shader_motion} ({@code full} or {@code reduce}) overrides
 * {@code shader.reducedMotion}; Android's animator duration scale of 0 also reduces motion.
 * Reduced motion also disables glitch bursts, which are the only flashing content here.
 */
public final class ShaderConfig {
    /** Settings.Global override for motion: {@code full} or {@code reduce}. */
    public static final String MOTION_SETTING = "remotif_shader_motion";
    public static final String BLOB = "blob";
    public static final String GLITCH = "glitch";
    /** Remotif Signature's folded-satin sculpture ({@code assets/shader/silk.frag}); never glitches. */
    public static final String SILK = "silk";
    /** The live sky ({@code assets/shader/atmos.frag}): real weather, daylight and season; never glitches. */
    public static final String ATMOS = "atmos";
    /** Live open-ocean sunset, reduced TV profile ({@code assets/shader/ocean.frag}); never glitches. */
    public static final String OCEAN = "ocean";
    /**
     * Ray-marched 3D scenes ({@code assets/shader/<name>.frag}): {@code wormhole} (hexagonal
     * tunnel flight), {@code outrun} (wireframe landscape), {@code liquid} (chrome metaballs),
     * {@code orrery} (a brass armillary sphere) and {@code planet} (a world from orbit). They
     * share the base uniforms, never glitch, and sit on the base pass like {@code silk}.
     */
    /** The author's own GLSL ({@code shader.source}); the open-ended real-time scene. */
    public static final String CUSTOM = "custom";
    /** A staged looping video ({@code shader.video}), decoded on the hardware decoder and drawn cover-fit. */
    public static final String VIDEO = "video";
    /** Largest accepted {@code shader.source}. */
    static final int MAX_SOURCE = 32_768;
    /** Staged media ids: lowercase letters, digits, dot, dash and underscore. */
    public static final java.util.regex.Pattern MEDIA_ID =
            java.util.regex.Pattern.compile("[a-z0-9][a-z0-9._-]{0,63}");
    private static final java.util.Set<String> SCENES_3D = java.util.Set.of(
            "wormhole", "outrun", "liquid", "orrery", "planet", OCEAN);

    /**
     * Pixels the base pass renders. The GPU is pixel-bound, so each scene gets the most it holds
     * at 60 fps on the reference BRAVIA (Mali-G52): the cheap ray-marched scenes draw at 800x450,
     * the landscape at 576x324 and the rest at 640x360.
     */
    public static int[] sceneSize(ShaderConfig config) {
        if (config.size != null) return config.size.clone();
        return switch (config.scene) {
            case "video" -> new int[]{1920, 1080};
            case "ocean" -> new int[]{640, 360};
            case "custom", "liquid", "planet", "orrery" -> new int[]{800, 450};
            case "outrun" -> new int[]{576, 324};
            default -> new int[]{640, 360};
        };
    }

    /** Fragment program for the base pass: {@code blob} (blob and glitch), {@code silk}, {@code atmos} or a 3D scene. */
    public final String scene;
    public final float speed;
    /** atmos only: seasonal motes strength (leaves, petals, fireflies, glints), 0-1. */
    public final float motes;
    /** atmos only: seasonal grading and motes by date (true) or a neutral year-round sky. */
    public final boolean seasonal;
    /** atmos only: 0 open sky, 1 warm city bokeh, 2 neon city bokeh ({@code backdrop}). */
    public final int backdrop;
    /**
     * atmos city only: where the legibility shade sits, as window fractions with y up
     * ({@code shade: {"x": px, "y": px}} in the 1920x1080 design space; default behind a clock
     * at the top left).
     */
    public final float shadeX, shadeY;
    public final float softness;
    public final float deformation;
    public final float intensity;
    public final boolean reducedMotion;
    public final float[] colorA1;
    public final float[] colorA2;
    public final float[] colorB1;
    public final float[] colorB2;
    public final float[] highlight;
    public final float[] bgTop;
    public final float[] bgBottom;
    /** Non-null only when the glitch filter runs; reduced motion always disables it. */
    public final Glitch glitch;
    /** {@code custom}: the author's fragment shader body (see {@code assets/shader/custom_preamble.glsl}). */
    public final String source;
    /** {@code video} scene, or a {@code custom} shader that samples {@code uVideo}: a staged media id. */
    public final String video;
    /** Author parameters, exposed to custom and video shaders as {@code uP0..uP7}. */
    public final float[] params;
    /** Loop length in seconds, exposed as {@code uLoop}; motion periodic in it also bakes to a seamless video. */
    public final float loopSeconds;
    /** Requested render size; null picks the scene's default. The adaptive governor may lower it. */
    public final int[] size;
    /** Lower the render size automatically when frames run long. */
    public final boolean adaptive;

    /** The glitch filter's authored timing and shader parameters. */
    public static final class Glitch {
        public final float intensity;
        public final float rgbShift;
        public final float blockDensity;
        public final float mirror;
        public final float colorBars;
        public final float scanlines;
        public final int intervalMs;
        public final int burstMs;

        Glitch(float intensity, float rgbShift, float blockDensity, float mirror,
               float colorBars, float scanlines, int intervalMs, int burstMs) {
            this.intensity = intensity;
            this.rgbShift = rgbShift;
            this.blockDensity = blockDensity;
            this.mirror = mirror;
            this.colorBars = colorBars;
            this.scanlines = scanlines;
            this.intervalMs = intervalMs;
            this.burstMs = burstMs;
        }
    }

    private ShaderConfig(String scene, float motes, boolean seasonal, int backdrop, float shadeX, float shadeY,
                         float speed, float softness, float deformation, float intensity,
                         boolean reducedMotion, float[][] colors, float[][] background,
                         Glitch glitch, String source, String video, float[] params,
                         float loopSeconds, int[] size, boolean adaptive) {
        this.source = source;
        this.video = video;
        this.params = params;
        this.loopSeconds = loopSeconds;
        this.size = size;
        this.adaptive = adaptive;
        this.scene = scene;
        this.motes = motes;
        this.seasonal = seasonal;
        this.backdrop = backdrop;
        this.shadeX = shadeX;
        this.shadeY = shadeY;
        this.speed = speed;
        this.softness = softness;
        this.deformation = deformation;
        this.intensity = intensity;
        this.reducedMotion = reducedMotion;
        this.colorA1 = colors[0];
        this.colorA2 = colors[1];
        this.colorB1 = colors[2];
        this.colorB2 = colors[3];
        this.highlight = colors[4];
        this.bgTop = background[0];
        this.bgBottom = background[1];
        this.glitch = glitch;
    }

    /** Null when the document has no enabled, supported shader object. */
    public static ShaderConfig from(ThemeDocument doc, Context context) {
        if (doc == null) return null;
        JsonElement raw = doc.extra().get("shader");
        if (raw == null || !raw.isJsonObject()) return null;
        JsonObject shader = raw.getAsJsonObject();
        if (shader.has("enabled") && shader.get("enabled").isJsonPrimitive()
                && !shader.get("enabled").getAsBoolean()) {
            return null;
        }
        String name = text(shader, "name", BLOB).trim().toLowerCase(java.util.Locale.ROOT);
        boolean scene3d = SCENES_3D.contains(name) || name.equals(CUSTOM) || name.equals(VIDEO);
        if (!name.isEmpty() && !name.equals(BLOB) && !name.equals(GLITCH) && !name.equals(SILK)
                && !name.equals(ATMOS) && !scene3d) {
            return null;
        }
        String source = text(shader, "source", "");
        if (source.length() > MAX_SOURCE) source = "";
        String video = text(shader, "video", "").trim();
        if (!video.isEmpty() && !MEDIA_ID.matcher(video).matches()) video = "";
        // A custom scene without code, or a video scene without media, has nothing to draw.
        if (name.equals(CUSTOM) && source.trim().isEmpty()) return null;
        if (name.equals(VIDEO) && video.isEmpty()) return null;
        float[] params = new float[8];
        if (shader.has("params") && shader.get("params").isJsonArray()) {
            JsonArray list = shader.getAsJsonArray("params");
            for (int i = 0; i < params.length && i < list.size(); i++) {
                JsonElement e = list.get(i);
                if (e.isJsonPrimitive() && e.getAsJsonPrimitive().isNumber()
                        && Double.isFinite(e.getAsDouble())) {
                    params[i] = clamp((float) e.getAsDouble(), -10_000f, 10_000f);
                }
            }
        }
        float loopSeconds = clamp((float) number(shader, "loopSeconds", 12), 1f, 120f);
        boolean adaptive = bool(shader, "adaptive", true);
        int[] size = null;
        if (shader.has("size") && shader.get("size").isJsonArray() && shader.getAsJsonArray("size").size() == 2) {
            JsonArray pair = shader.getAsJsonArray("size");
            if (pair.get(0).isJsonPrimitive() && pair.get(1).isJsonPrimitive()
                    && pair.get(0).getAsJsonPrimitive().isNumber() && pair.get(1).getAsJsonPrimitive().isNumber()) {
                size = new int[]{(int) clamp(pair.get(0).getAsInt(), 160f, 1920f),
                        (int) clamp(pair.get(1).getAsInt(), 90f, 1080f)};
            }
        }
        boolean silk = SILK.equals(name) || scene3d;
        boolean atmos = ATMOS.equals(name);
        boolean ocean = OCEAN.equals(name);
        float motes = clamp((float) number(shader, "motes", 0.8), 0f, 1f);
        boolean seasonal = bool(shader, "seasonal", true);
        String backdropName = text(shader, "backdrop", "sky").trim().toLowerCase(java.util.Locale.ROOT);
        int backdrop = backdropName.equals("city") ? 1 : backdropName.equals("neon") ? 2 : 0;
        float shadeX = 0.17f, shadeY = 0.68f;
        if (shader.has("shade") && shader.get("shade").isJsonObject()) {
            JsonObject shade = shader.getAsJsonObject("shade");
            shadeX = clamp((float) number(shade, "x", 326) / 1920f, 0f, 1f);
            shadeY = 1f - clamp((float) number(shade, "y", 346) / 1080f, 0f, 1f);
        }

        float speed = clamp((float) number(shader, "speed", 0.55), 0f, 2f);
        float softness = clamp((float) number(shader, "softness", 0.82), 0f, 1f);
        float deformation = clamp((float) number(shader, "deformation", 0.62), 0f, 1f);
        float intensity = clamp((float) number(shader, "intensity", 0.9), 0f, 1f);
        boolean reduced = bool(shader, "reducedMotion", false);

        float[][] defaults = ocean
                ? new float[][]{rgb(0x061A2B), rgb(0xFF7A3D), rgb(0x0E5A6E), rgb(0x141B3D), rgb(0xFFD9A0)}
                : new float[][]{rgb(0x0B2E44), rgb(0x1E6D7A), rgb(0x2A0C2E), rgb(0x7A1E4E), rgb(0x35E8F3)};
        float[][] colors = colorList(doc, shader.get("colors"), defaults, 5);
        float[][] bgDefaults = ocean
                ? new float[][]{rgb(0x0A1026), rgb(0xF2793F)}
                : new float[][]{rgb(0x04060C), rgb(0x0A1220)};
        float[][] background = colorList(doc, shader.get("background"), bgDefaults, 2);

        ContentResolver cr = context.getContentResolver();
        String motion = setting(cr, MOTION_SETTING);
        if ("reduce".equalsIgnoreCase(String.valueOf(motion).trim())) reduced = true;
        if ("full".equalsIgnoreCase(String.valueOf(motion).trim())) reduced = false;
        try {
            if (Settings.Global.getFloat(cr, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f) {
                reduced = true;
            }
        } catch (RuntimeException ignored) {
        }

        JsonObject glitchObject = object(shader, "glitch");
        Glitch glitch = null;
        boolean glitchRequested = !silk && !atmos
                && (GLITCH.equals(name) || bool(glitchObject, "enabled", false));
        // Bursts are the only flashing content in the shader; reduced motion removes them
        // entirely rather than slowing them down.
        if (glitchRequested && !reduced) {
            glitch = new Glitch(
                    clamp((float) number(glitchObject, "intensity", 0.35), 0f, 1f),
                    clamp((float) number(glitchObject, "rgbShift", 6), 0f, 20f),
                    clamp((float) number(glitchObject, "blockDensity", 10), 2f, 50f),
                    clamp((float) number(glitchObject, "mirror", 0.3), 0f, 1f),
                    clamp((float) number(glitchObject, "colorBars", 0.2), 0f, 1f),
                    clamp((float) number(glitchObject, "scanlines", 0.2), 0f, 1f),
                    // At least 3 s between bursts: no strobing, at any authored interval.
                    (int) Math.round(clamp((float) number(glitchObject, "intervalMs", 9000),
                            3000f, 120_000f)),
                    (int) Math.round(clamp((float) number(glitchObject, "burstMs", 180),
                            80f, 800f)));
            if (glitch.intensity <= 0.001f) glitch = null;
        }
        return new ShaderConfig(scene3d ? name : silk ? SILK : atmos ? ATMOS : BLOB, motes, seasonal, backdrop, shadeX, shadeY, speed, softness, deformation, intensity, reduced, colors,
                background, glitch, name.equals(CUSTOM) ? source : null, video.isEmpty() ? null : video,
                params, loopSeconds, size, adaptive);
    }

    private static float[][] colorList(ThemeDocument doc, JsonElement element,
                                       float[][] defaults, int count) {
        float[][] out = new float[count][3];
        for (int i = 0; i < count; i++) out[i] = defaults[Math.min(i, defaults.length - 1)];
        if (element == null || !element.isJsonArray()) return out;
        JsonArray array = element.getAsJsonArray();
        for (int i = 0; i < count && i < array.size(); i++) {
            JsonElement item = array.get(i);
            if (!item.isJsonPrimitive()) continue;
            String token = item.getAsString();
            if (!token.startsWith("#")) {
                String resolved = doc.theme().colors().get(token);
                if (resolved != null) token = resolved;
            }
            float[] color = parse(token);
            if (color != null) out[i] = color;
        }
        return out;
    }

    private static float[] parse(String value) {
        if (value == null || !value.startsWith("#")) return null;
        String hex = value.substring(1);
        if (hex.length() != 6 && hex.length() != 8) return null;
        try {
            int r = Integer.parseInt(hex.substring(0, 2), 16);
            int g = Integer.parseInt(hex.substring(2, 4), 16);
            int b = Integer.parseInt(hex.substring(4, 6), 16);
            return new float[]{r / 255f, g / 255f, b / 255f};
        } catch (NumberFormatException e) {
            return null;
        }
    }

    private static float[] rgb(int value) {
        return new float[]{((value >> 16) & 0xFF) / 255f,
                ((value >> 8) & 0xFF) / 255f, (value & 0xFF) / 255f};
    }

    private static String setting(ContentResolver cr, String key) {
        try {
            return Settings.Global.getString(cr, key);
        } catch (RuntimeException e) {
            return null;
        }
    }

    private static JsonObject object(JsonObject o, String key) {
        if (o == null) return null;
        JsonElement v = o.get(key);
        return v != null && v.isJsonObject() ? v.getAsJsonObject() : null;
    }

    private static double number(JsonObject o, String key, double fallback) {
        if (o == null) return fallback;
        JsonElement v = o.get(key);
        if (v == null || !v.isJsonPrimitive() || !v.getAsJsonPrimitive().isNumber()) return fallback;
        double d = v.getAsDouble();
        return Double.isFinite(d) ? d : fallback;
    }

    private static boolean bool(JsonObject o, String key, boolean fallback) {
        if (o == null) return fallback;
        JsonElement v = o.get(key);
        return v != null && v.isJsonPrimitive() && v.getAsJsonPrimitive().isBoolean()
                ? v.getAsBoolean() : fallback;
    }

    private static String text(JsonObject o, String key, String fallback) {
        JsonElement v = o.get(key);
        return v != null && v.isJsonPrimitive() ? v.getAsString() : fallback;
    }

    private static float clamp(float v, float lo, float hi) {
        return v < lo ? lo : v > hi ? hi : v;
    }
}
