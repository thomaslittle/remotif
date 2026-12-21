package com.gathin.tvhome.design.glass;

/**
 * Pure clamps and alpha math for app-card glass. Kept out of the Android view so the
 * authored ranges and compositing rules stay testable without a TV.
 */
public final class CardGlassMath {
    public static final double MIN_BODY_OPACITY = 0.2;
    public static final double MAX_BODY_OPACITY = 1.0;
    public static final double MAX_BLUR = 32.0;

    private CardGlassMath() {}

    public static float bodyOpacity(double value) {
        return (float) Math.max(MIN_BODY_OPACITY, Math.min(MAX_BODY_OPACITY, value));
    }

    public static float blur(double value) {
        return (float) Math.max(0, Math.min(MAX_BLUR, value));
    }

    /** Preserve RGB, multiply the existing alpha by the authored body opacity. */
    public static int bodyColor(int color, float opacity) {
        int alpha = Math.round(((color >>> 24) & 0xff) * Math.max(0f, Math.min(1f, opacity)));
        return (color & 0x00ffffff) | (alpha << 24);
    }

    /** Blur radius in the downsampled backdrop node, bounded to keep the GPU pass cheap. */
    public static float nodeBlur(float canvasRadius, int sourceWidth, int nodeWidth) {
        if (sourceWidth <= 0 || nodeWidth <= 0) return 0;
        float scaled = canvasRadius * nodeWidth / sourceWidth;
        return Math.max(0.5f, Math.min(24f, scaled));
    }
}
