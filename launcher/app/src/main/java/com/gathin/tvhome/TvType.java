package com.gathin.tvhome;

import android.content.Context;
import android.graphics.Typeface;

/**
 * Remotif's TV type faces. The launcher previously shipped a single Outfit Thin
 * file, so "bold" text rendered hairline. These are the official Outfit Regular
 * and Bold (SIL OFL) loaded from assets.
 */
public final class TvType {
    private static Typeface regular;
    private static Typeface bold;

    private TvType() {
    }

    public static synchronized Typeface regular(Context context) {
        if (regular == null) regular = load(context, "fonts/outfit_regular.ttf");
        return regular;
    }

    public static synchronized Typeface bold(Context context) {
        if (bold == null) bold = load(context, "fonts/outfit_semibold.ttf");
        return bold;
    }

    /** Picks the face for a {@link Typeface#BOLD}-style flag. */
    public static Typeface of(Context context, int style) {
        return style == Typeface.BOLD ? bold(context) : regular(context);
    }

    private static Typeface load(Context context, String asset) {
        try {
            return Typeface.createFromAsset(context.getAssets(), asset);
        } catch (RuntimeException missing) {
            return Typeface.SANS_SERIF;
        }
    }
}
