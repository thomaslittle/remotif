package com.gathin.tvhome;

import android.content.Context;
import android.provider.Settings;

import com.gathin.tvhome.core.home.HomeLayout;

import java.util.Locale;

/** Settings baked into the launcher APK in res/values/config.xml. */
final class BackdropConfig {
    final String source;
    final long intervalMs;
    final String queriesCsv;
    final String[] urls;
    final String feedUrl;
    final String folder;
    final String image;
    final String color;

    private BackdropConfig(String source, long intervalMs, String queriesCsv, String[] urls,
            String feedUrl, String folder, String image, String color) {
        this.source = source;
        this.intervalMs = intervalMs;
        this.queriesCsv = queriesCsv;
        this.urls = urls;
        this.feedUrl = feedUrl;
        this.folder = folder;
        this.image = image;
        this.color = color;
    }

    static BackdropConfig from(Context context) {
        BackdropConfig base = fromResources(context);
        HomeLayout layout = HomeLayout.decode(
                Settings.Global.getString(context.getContentResolver(), HomeLayout.SETTING));
        if (layout == null) return base;
        String source = layout.backdropSource == null ? base.source : layout.backdropSource;
        String color = layout.backdropColor == null ? base.color : layout.backdropColor;
        return new BackdropConfig(source, base.intervalMs, base.queriesCsv, base.urls, base.feedUrl,
                base.folder, base.image, color);
    }

    private static BackdropConfig fromResources(Context context) {
        String requested = context.getString(R.string.backdrop_source).trim().toLowerCase(Locale.US);
        String source = switch (requested) {
            case "nasa", "urls", "feed", "folder", "solid", "image" -> requested;
            default -> "nasa";
        };
        return new BackdropConfig(source,
                Math.max(1, context.getResources().getInteger(R.integer.backdrop_interval_seconds))
                        * 1000L,
                context.getString(R.string.backdrop_queries),
                context.getResources().getStringArray(R.array.backdrop_urls),
                context.getString(R.string.backdrop_feed_url).trim(),
                context.getString(R.string.backdrop_folder).trim(),
                context.getString(R.string.backdrop_image).trim(),
                context.getString(R.string.backdrop_color).trim());
    }
}
