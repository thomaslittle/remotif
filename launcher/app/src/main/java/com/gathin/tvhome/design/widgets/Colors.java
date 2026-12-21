package com.gathin.tvhome.design.widgets;

/** ARGB color math for widgets (pure Java: unit tested without Android). */
final class Colors {
    private Colors() {}

    static int alpha(int c) {
        return c >>> 24;
    }

    static int withAlpha(int c, int alpha) {
        return (Math.max(0, Math.min(255, alpha)) << 24) | (c & 0x00FFFFFF);
    }

    /** Multiplies the existing alpha by {@code factor}. */
    static int fade(int c, float factor) {
        return withAlpha(c, Math.round(alpha(c) * Math.max(0f, Math.min(1f, factor))));
    }

    /** Per-channel linear blend from {@code a} (t=0) to {@code b} (t=1), alpha included. */
    static int mix(int a, int b, float t) {
        t = Math.max(0f, Math.min(1f, t));
        int aa = a >>> 24, ar = (a >> 16) & 0xFF, ag = (a >> 8) & 0xFF, ab = a & 0xFF;
        int ba = b >>> 24, br = (b >> 16) & 0xFF, bg = (b >> 8) & 0xFF, bb = b & 0xFF;
        return (Math.round(aa + (ba - aa) * t) << 24)
                | (Math.round(ar + (br - ar) * t) << 16)
                | (Math.round(ag + (bg - ag) * t) << 8)
                | Math.round(ab + (bb - ab) * t);
    }

    /** Moves the color toward white by {@code amount}, keeping its alpha. */
    static int lift(int c, float amount) {
        return withAlpha(mix(c | 0xFF000000, 0xFFFFFFFF, amount), alpha(c));
    }

    /** Moves the color toward black by {@code amount}, keeping its alpha. */
    static int deepen(int c, float amount) {
        return withAlpha(mix(c | 0xFF000000, 0xFF000000, amount), alpha(c));
    }

    /** Source-over composite of {@code fg} on an opaque {@code bg}. */
    static int over(int fg, int bg) {
        float a = alpha(fg) / 255f;
        return mix(bg | 0xFF000000, fg | 0xFF000000, a);
    }

    /** WCAG relative luminance of the opaque color. */
    static double luminance(int c) {
        return 0.2126 * channel((c >> 16) & 0xFF) + 0.7152 * channel((c >> 8) & 0xFF)
                + 0.0722 * channel(c & 0xFF);
    }

    private static double channel(int v) {
        double s = v / 255.0;
        return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
    }

    static double contrast(int a, int b) {
        double la = luminance(a), lb = luminance(b);
        return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
    }

    /** The candidate with the highest contrast against {@code background}. */
    static int bestInk(int background, int... candidates) {
        int best = candidates[0];
        double score = -1;
        for (int c : candidates) {
            double s = contrast(background, c);
            if (s > score) {
                score = s;
                best = c;
            }
        }
        return best;
    }

    /** {@code preferred} when it reads (≥ 3:1) on {@code background}, else a near-black or cream ink. */
    static int legibleInk(int background, int preferred) {
        if (alpha(preferred) > 0 && contrast(background, preferred) >= 3.0) return preferred;
        return bestInk(background, 0xFF16140F, 0xFFF4EEE2);
    }
}
