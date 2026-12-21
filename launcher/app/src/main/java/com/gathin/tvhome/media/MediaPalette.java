package com.gathin.tvhome.media;

import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.Map;

/** Pure bounded color extraction. Called once per artwork identity, off the UI thread. */
public final class MediaPalette {
    private static final int BLACK = 0xff000000;
    private static final int WHITE = 0xffffffff;
    private static final int SWATCHES = 12;

    private MediaPalette() {}

    /**
     * Accepts an exact, at most 64 by 64 ARGB sample without modifying it.
     * Mostly transparent pixels are ignored; no visible pixels yields an empty runtime overlay.
     * All six returned roles are opaque. Text/muted meet 4.5:1 and accent/border meet 3:1
     * against both solid surfaces. The renderer must check its actual composite surfaces too.
     */
    public static Map<String, Integer> extract(int[] argb, int width, int height) {
        if (argb == null || width < 1 || height < 1 || width > 64 || height > 64
                || argb.length != width * height) {
            throw new IllegalArgumentException("Expected an exact 1..64 by 1..64 ARGB sample");
        }
        // Four bits per channel: fixed 4096-bin working set, independent of input entropy.
        int[] counts = new int[4096];
        int[] reds = new int[4096], greens = new int[4096], blues = new int[4096];
        for (int pixel : argb) {
            if ((pixel >>> 24) < 128) continue;
            int r = (pixel >> 16) & 255, g = (pixel >> 8) & 255, b = pixel & 255;
            int bin = ((r >> 4) << 8) | ((g >> 4) << 4) | (b >> 4);
            counts[bin]++;
            reds[bin] += r; greens[bin] += g; blues[bin] += b;
        }
        int[] colors = new int[SWATCHES], populations = new int[SWATCHES];
        int size = 0;
        for (int bin = 0; bin < counts.length; bin++) {
            int count = counts[bin];
            if (count == 0) continue;
            int at = 0;
            // Equal population is ordered by RGB bin, not source pixel order.
            while (at < size && populations[at] >= count) at++;
            if (at == SWATCHES) continue;
            for (int i = Math.min(size, SWATCHES - 1); i > at; i--) {
                colors[i] = colors[i - 1]; populations[i] = populations[i - 1];
            }
            colors[at] = rgb(Math.round((float) reds[bin] / count),
                    Math.round((float) greens[bin] / count), Math.round((float) blues[bin] / count));
            populations[at] = count;
            size = Math.min(size + 1, SWATCHES);
        }
        if (size == 0) return Collections.emptyMap();

        int background = colors[0];
        double bgLum = luminance(background);
        int text = contrast(1, bgLum) >= contrast(0, bgLum) ? WHITE : BLACK;
        // Move the panel away from the text luminance so one foreground works on both surfaces.
        int panel = blend(background, text == WHITE ? BLACK : WHITE, .08);
        double panelLum = luminance(panel);
        int accent = colors[0];
        double bestScore = -1;
        for (int i = 0; i < size; i++) {
            double ratio = surfaceContrast(colors[i], bgLum, panelLum);
            double score = saturation(colors[i]) * (ratio >= 3 ? 1 + ratio / 10 : .6);
            if (score > bestScore) { bestScore = score; accent = colors[i]; }
        }
        accent = readable(accent, text, bgLum, panelLum, 3);
        int border = accent;
        double bestDistance = -1;
        for (int i = 0; i < size; i++) {
            double distance = distance(colors[i], background) + distance(colors[i], accent);
            if (distance > bestDistance) { bestDistance = distance; border = colors[i]; }
        }
        border = readable(border, text, bgLum, panelLum, 3);
        int muted = readable(blend(text, background, .35), text, bgLum, panelLum, 4.5);
        Map<String, Integer> roles = new LinkedHashMap<>();
        roles.put("background", background);
        roles.put("panel", panel);
        roles.put("text", text);
        roles.put("muted", muted);
        roles.put("accent", accent);
        roles.put("border", border);
        return Collections.unmodifiableMap(roles);
    }

    private static int readable(int color, int text, double background, double panel, double minimum) {
        for (int step = 0; step <= 32; step++) {
            int candidate = blend(color, text, step / 32.0);
            if (surfaceContrast(candidate, background, panel) >= minimum) return candidate;
        }
        return text; // Text is guaranteed readable on both surfaces by construction.
    }

    private static double surfaceContrast(int color, double background, double panel) {
        double value = luminance(color);
        return Math.min(contrast(value, background), contrast(value, panel));
    }

    private static double contrast(double a, double b) {
        return (Math.max(a, b) + .05) / (Math.min(a, b) + .05);
    }

    private static double luminance(int color) {
        return .2126 * linear((color >> 16) & 255)
                + .7152 * linear((color >> 8) & 255) + .0722 * linear(color & 255);
    }

    private static double linear(int channel) {
        double value = channel / 255.0;
        return value <= .04045 ? value / 12.92 : Math.pow((value + .055) / 1.055, 2.4);
    }

    private static double saturation(int color) {
        double r = ((color >> 16) & 255) / 255.0, g = ((color >> 8) & 255) / 255.0,
                b = (color & 255) / 255.0;
        double high = Math.max(r, Math.max(g, b)), low = Math.min(r, Math.min(g, b));
        if (high == low) return 0;
        return (high - low) / (1 - Math.abs(high + low - 1));
    }

    private static int blend(int a, int b, double fraction) {
        return rgb(channelBlend((a >> 16) & 255, (b >> 16) & 255, fraction),
                channelBlend((a >> 8) & 255, (b >> 8) & 255, fraction),
                channelBlend(a & 255, b & 255, fraction));
    }

    private static int channelBlend(int a, int b, double fraction) {
        return (int) Math.round(a + (b - a) * fraction);
    }

    private static double distance(int a, int b) {
        int r = ((a >> 16) & 255) - ((b >> 16) & 255),
                g = ((a >> 8) & 255) - ((b >> 8) & 255), blue = (a & 255) - (b & 255);
        return Math.sqrt(r * r + g * g + blue * blue);
    }

    private static int rgb(int r, int g, int b) {
        return BLACK | (r << 16) | (g << 8) | b;
    }
}
