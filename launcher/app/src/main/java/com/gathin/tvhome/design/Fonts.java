package com.gathin.tvhome.design;

import android.content.Context;
import android.content.res.Resources;
import android.graphics.Typeface;
import android.graphics.fonts.Font;
import android.graphics.fonts.FontFamily;
import android.graphics.fonts.FontStyle;
import android.os.Build;
import android.util.Log;

import com.gathin.tvhome.R;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.Locale;
import java.util.Map;
import java.util.TreeMap;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Bundled design typefaces (docs/designs.md "Fonts"). Gradle copies {@code brand/fonts/designs}
 * into generated {@code res/font}. Static families pick a file by weight or italic; variable
 * families get {@code 'wght' N} plus any extra axes as font variation settings.
 *
 * <p>API 29+ builds a {@link Font} straight from the resource, which applies axes reliably. API
 * 26–28 has no resource-based builder that takes axes, so the file is copied once into
 * no-backup storage and opened with {@link Typeface.Builder}.
 */
public final class Fonts {
    private static final String TAG = "Fonts";
    private static final Map<String, Typeface> CACHE = new ConcurrentHashMap<>();

    private Fonts() {}

    /** Typeface for a FontSpec; unknown families are Outfit. Never null. */
    public static Typeface typeface(Context context, String family, int weight, boolean italic,
            Map<String, Double> axes) {
        int w = Math.max(1, Math.min(1000, weight));
        String fam = family == null ? "Outfit" : family.trim();
        TreeMap<String, Double> sorted = new TreeMap<>();
        if (axes != null) {
            axes.forEach((tag, value) -> {
                // OpenType axis tags are four printable characters; wght comes from the weight.
                if (tag != null && tag.length() == 4 && !tag.equals("wght") && value != null
                        && Double.isFinite(value) && tag.matches("[A-Za-z0-9 ]{4}")) {
                    sorted.put(tag, value);
                }
            });
        }
        String key = fam.toLowerCase(Locale.ROOT) + "|" + w + "|" + italic + "|" + sorted;
        Typeface cached = CACHE.get(key);
        if (cached != null) return cached;
        Typeface built = build(context.getApplicationContext(), fam, w, italic, sorted);
        CACHE.put(key, built);
        return built;
    }

    private static Typeface build(Context context, String family, int weight, boolean italic,
            TreeMap<String, Double> axes) {
        int res = resource(family, weight, italic);
        boolean variable = variable(family);
        String settings = variable ? variationSettings(weight, axes) : "";
        // Only Instrument Serif ships an italic file. Elsewhere the font is declared upright and the
        // typeface asks for italic, which lets the text stack synthesise the slant.
        boolean italicFile = italic && res == R.font.instrument_serif_italic;
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                Font.Builder builder = new Font.Builder(context.getResources(), res)
                        .setWeight(weight)
                        .setSlant(italicFile ? FontStyle.FONT_SLANT_ITALIC : FontStyle.FONT_SLANT_UPRIGHT);
                if (!settings.isEmpty()) builder.setFontVariationSettings(settings);
                Font font = builder.build();
                return new Typeface.CustomFallbackBuilder(new FontFamily.Builder(font).build())
                        .setStyle(new FontStyle(weight, italic ? FontStyle.FONT_SLANT_ITALIC : FontStyle.FONT_SLANT_UPRIGHT))
                        .setSystemFallback("sans-serif")
                        .build();
            }
            File file = copied(context, res);
            if (file != null) {
                Typeface.Builder builder = new Typeface.Builder(file).setWeight(weight).setItalic(italicFile);
                if (!settings.isEmpty()) builder.setFontVariationSettings(settings);
                Typeface typeface = builder.build();
                if (typeface != null) return typeface;
            }
            return context.getResources().getFont(res);
        } catch (Exception | OutOfMemoryError e) {
            Log.w(TAG, "could not load " + family + "; using the system face", e);
            return Typeface.create(Typeface.SANS_SERIF, italic ? Typeface.ITALIC : Typeface.NORMAL);
        }
    }

    static String variationSettings(int weight, Map<String, Double> axes) {
        StringBuilder out = new StringBuilder("'wght' ").append(weight);
        axes.forEach((tag, value) -> out.append(", '").append(tag).append("' ")
                .append(String.format(Locale.ROOT, "%.2f", value)));
        return out.toString();
    }

    /** The contract's family table. */
    static int resource(String family, int weight, boolean italic) {
        switch (family.toLowerCase(Locale.ROOT)) {
            case "anton": return R.font.anton_regular;
            case "archivo black": return R.font.archivoblack_regular;
            case "montserrat": return R.font.montserrat;
            case "oswald": return R.font.oswald;
            case "league spartan": return R.font.leaguespartan;
            case "lilita one": return R.font.lilitaone_regular;
            case "jaro": return R.font.jaro;
            case "geist": return R.font.geist;
            case "rethink sans": return R.font.rethinksans;
            case "inter": return R.font.inter;
            case "poppins":
                if (weight < 150) return R.font.poppins_thin;
                if (weight < 250) return R.font.poppins_extralight;
                if (weight < 350) return R.font.poppins_light;
                if (weight < 450) return R.font.poppins_regular;
                if (weight < 550) return R.font.poppins_medium;
                if (weight < 650) return R.font.poppins_semibold;
                if (weight < 750) return R.font.poppins_bold;
                if (weight < 850) return R.font.poppins_extrabold;
                return R.font.poppins_black;
            case "instrument serif":
                return italic ? R.font.instrument_serif_italic : R.font.instrument_serif;
            case "fraunces":
                return R.font.fraunces;
            case "ibm plex mono":
                return weight >= 500 ? R.font.plex_mono_medium : R.font.plex_mono;
            case "space grotesk":
                return R.font.space_grotesk;
            case "jetbrains mono":
                return R.font.jetbrains_mono;
            case "bebas neue":
                return R.font.bebas_neue;
            case "barlow condensed":
                return weight >= 600 ? R.font.barlow_condensed_semibold : R.font.barlow_condensed_medium;
            case "bricolage grotesque":
                return R.font.bricolage;
            case "syne":
                return R.font.syne;
            case "cormorant garamond":
                return R.font.cormorant;
            case "unbounded":
                return R.font.unbounded;
            default:
                return R.font.outfit;
        }
    }

    static boolean variable(String family) {
        switch (family.toLowerCase(Locale.ROOT)) {
            case "instrument serif":
            case "ibm plex mono":
            case "bebas neue":
            case "barlow condensed":
            case "anton":
            case "archivo black":
            case "lilita one":
            case "jaro":
            case "poppins":
                return false;
            default:
                return true;
        }
    }

    /** API 26–28: a private file copy of a font resource, made once. */
    private static File copied(Context context, int res) {
        Resources resources = context.getResources();
        File dir = new File(context.getNoBackupFilesDir(), "design-fonts");
        File file = new File(dir, resources.getResourceEntryName(res) + ".ttf");
        if (file.isFile() && file.length() > 0) return file;
        dir.mkdirs();
        File temp = new File(dir, file.getName() + ".tmp");
        try (InputStream in = resources.openRawResource(res); OutputStream out = new FileOutputStream(temp)) {
            byte[] buffer = new byte[64 * 1024];
            int read;
            while ((read = in.read(buffer)) != -1) out.write(buffer, 0, read);
        } catch (Exception e) {
            temp.delete();
            return null;
        }
        return temp.renameTo(file) ? file : null;
    }
}
