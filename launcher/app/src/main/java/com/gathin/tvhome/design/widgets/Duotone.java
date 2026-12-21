package com.gathin.tvhome.design.widgets;

/**
 * Luminance → two-ink mapping for the image widget, on ARGB pixel arrays. Pure Java.
 *
 * <p>A newspaper duotone keeps the shadows in the dark ink and the paper in the light one, with a
 * gentle S-curve so midtones do not go muddy. Each output channel is interpolated in its own
 * 256-entry table, so the result is clamped exactly (no ColorMatrix overshoot).
 */
public final class Duotone {

    private final int[] table = new int[256];

    /**
     * @param dark ARGB for black, {@code light} ARGB for white
     * @param contrast 0 = linear, 1 = full smoothstep S-curve
     */
    public Duotone(int dark, int light, double contrast) {
        int dr = (dark >> 16) & 255, dg = (dark >> 8) & 255, db = dark & 255;
        int lr = (light >> 16) & 255, lg = (light >> 8) & 255, lb = light & 255;
        for (int i = 0; i < 256; i++) {
            double t = i / 255.0;
            double s = t * t * (3 - 2 * t);
            double v = t + contrast * (s - t);
            int r = (int) Math.round(dr + (lr - dr) * v);
            int g = (int) Math.round(dg + (lg - dg) * v);
            int b = (int) Math.round(db + (lb - db) * v);
            table[i] = (clamp(r) << 16) | (clamp(g) << 8) | clamp(b);
        }
    }

    public static Duotone grayscale() {
        return new Duotone(0xFF000000, 0xFFFFFFFF, 0);
    }

    /** In place; alpha is preserved. */
    public void apply(int[] pixels) {
        for (int i = 0; i < pixels.length; i++) {
            int p = pixels[i];
            int l = luminance(p);
            pixels[i] = (p & 0xFF000000) | table[l];
        }
    }

    public int map(int argb) {
        return (argb & 0xFF000000) | table[luminance(argb)];
    }

    /** Rec. 709 luma on 8-bit sRGB values, integer arithmetic. */
    static int luminance(int p) {
        int r = (p >> 16) & 255, g = (p >> 8) & 255, b = p & 255;
        return (54 * r + 183 * g + 19 * b + 128) >> 8;
    }

    private static int clamp(int v) {
        return v < 0 ? 0 : Math.min(255, v);
    }
}
