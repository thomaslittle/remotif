package com.gathin.tvhome.design;

import java.util.Map;

/**
 * Theme colors (docs/designs.md "Colors"): {@code #RRGGBBAA} with alpha last, or {@code #RRGGBB}.
 * Plain Java so the parsing rules are tested on the JVM. Results are Android ARGB ints.
 */
public final class Colors {
    public static final int WHITE = 0xFFFFFFFF;

    private Colors() {}

    /** ARGB for a literal, or null when the value is not a color literal. */
    public static Integer parse(String value) {
        if (value == null) return null;
        String s = value.trim();
        if ((s.length() != 7 && s.length() != 9) || s.charAt(0) != '#') return null;
        long n = 0;
        for (int i = 1; i < s.length(); i++) {
            int digit = Character.digit(s.charAt(i), 16);
            if (digit < 0) return null;
            n = (n << 4) | digit;
        }
        if (s.length() == 7) return (int) (0xFF000000L | n);
        // Alpha last on the wire, first in Android.
        return (int) (((n & 0xFF) << 24) | (n >>> 8));
    }

    /**
     * A literal, or a token from the theme's color map. Null or blank uses {@code fallback};
     * unknown tokens (and tokens holding an invalid value) are white, as the contract says.
     */
    public static int resolve(String tokenOrLiteral, Map<String, String> tokens, int fallback) {
        if (tokenOrLiteral == null || tokenOrLiteral.trim().isEmpty()) return fallback;
        Integer literal = parse(tokenOrLiteral);
        if (literal != null) return literal;
        String value = tokens == null ? null : tokens.get(tokenOrLiteral.trim());
        Integer resolved = parse(value);
        return resolved == null ? WHITE : resolved;
    }

    /** Linear blend of two ARGB colors, channel by channel. */
    public static int lerp(int a, int b, float t) {
        float u = Math.max(0f, Math.min(1f, t));
        int aa = a >>> 24, ar = (a >> 16) & 0xFF, ag = (a >> 8) & 0xFF, ab = a & 0xFF;
        int ba = b >>> 24, br = (b >> 16) & 0xFF, bg = (b >> 8) & 0xFF, bb = b & 0xFF;
        return (Math.round(aa + (ba - aa) * u) << 24)
                | (Math.round(ar + (br - ar) * u) << 16)
                | (Math.round(ag + (bg - ag) * u) << 8)
                | Math.round(ab + (bb - ab) * u);
    }

    /** The color with its alpha multiplied by {@code alpha} (0–1). */
    public static int withAlpha(int color, float alpha) {
        int a = Math.round((color >>> 24) * Math.max(0f, Math.min(1f, alpha)));
        return (a << 24) | (color & 0x00FFFFFF);
    }
}
