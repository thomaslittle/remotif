package com.gathin.tvhome.design;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.os.Handler;
import android.view.View;

import com.gathin.tvhome.core.doc.ThemeDocument;

import java.util.List;
import java.util.concurrent.Executor;

/**
 * Everything a design widget may use. Implemented by the design host (Home or screensaver).
 * Widgets never read settings, start threads, or talk to the network except through this.
 * All lengths are device pixels unless a method says canvas units; {@link #px} converts.
 */
public interface DesignContext {

    Context android();

    ThemeDocument document();

    /** True on the screensaver surface: nothing is focusable and nothing launches. */
    boolean screensaver();

    /** Device pixels per 1920×1080 canvas unit. */
    float scale();

    default float px(double canvasUnits) {
        return (float) (canvasUnits * scale());
    }

    /** Resolved font token (unknown tokens fall back to the design's {@code body} or Outfit). */
    Font font(String token);

    /** Resolves a color token or literal {@code #RRGGBBAA}/{@code #RRGGBB}; null/blank → fallback. */
    int color(String tokenOrLiteral, int fallback);

    /** The design's {@code location}, else the v4 Home weather settings, else null (hide). */
    Place place();

    /** Background worker for network and disk. Results must be posted to {@link #main()}. */
    Executor io();

    Handler main();

    /**
     * HTTPS GET with a file cache keyed by {@code cacheKey}. Returns the cached body when it is
     * younger than {@code maxAgeMs}; otherwise fetches (10 s timeout) and caches. On failure
     * returns the last cached body of any age, or null. Never call on the main thread.
     */
    String fetch(String url, long maxAgeMs, String cacheKey);

    /** Validated blocking read for cache warm-up only; live widgets use observeFeed. Worker only. */
    default com.gathin.tvhome.core.feed.FeedStore.Snapshot fetchFeed(String url,long interval,String key,java.util.function.Predicate<String> valid) {
        return DesignNet.get(android()).refreshSnapshot(url,key,interval,valid);
    }

    /** Shared last-good feed with checked time/error; close the returned subscription on stop. */
    default Runnable observeFeed(String url,long interval,String key,java.util.function.Predicate<String> valid,
            java.util.function.Consumer<com.gathin.tvhome.core.feed.FeedStore.Snapshot> accept) {
        return DesignFeeds.get(android()).observe(url,interval,key,valid,accept);
    }

    /** Decoded, size-capped bitmap for an image URL, cached on disk. Worker thread only. */
    Bitmap fetchBitmap(String url, int maxWidthPx, String cacheKey);

    /**
     * HTTPS GET of a small binary product with a bounded on-disk cache. Returns the cached body
     * when younger than {@code maxAgeMs}; on failure returns null and keeps any older copy on disk.
     * Worker thread only.
     */
    byte[] fetchBytes(String url, long maxAgeMs, int maxBytes, String cacheKey);

    /** Subscribe to an image source in {@code sources[]}; called on main with each new item. */
    void observeSource(String sourceId, SourceListener listener);

    /** Shared low-resolution backdrop blur, or null when this surface has none. */
    default BackdropBlur backdropBlur() {
        return null;
    }

    /** Apps for a dock: explicit packages, or this TV's dock when {@code packages} is empty. */
    List<App> dockApps(List<String> packages);

    /** All launchable TV apps (leanback launcher entries), alphabetical. */
    List<App> allApps();

    /** Launch an app; ignored on the screensaver. */
    void launch(App app);

    /** {@code inputs}, {@code network} or {@code settings}. */
    void openSystem(String item);

    /** Name of the current network (Ethernet/Wi-Fi SSID) for the {@code network} action label. */
    String networkLabel();

    /**
     * Applies the design's focus motion (theme.motion.focus) to a focusable tile.
     * {@code ink}/{@code fill} are the tile's normal text and fill colors (used by invert/fill).
     */
    void attachFocus(View tile, int ink, int fill);

    /** Called every wall-clock minute (and once immediately on start) on main. */
    void onMinute(Runnable tick);

    /** Called every second on main while started. Use only for seconds/flip/analog/iss. */
    void onSecond(Runnable tick);

    /**
     * Called on vsync {@code fps} times a second (rounded to a divisor of 60) on main while started.
     * Every subscriber at a rate ticks on the same frames, so widgets that animate together cost
     * the screen one redraw, not one each.
     */
    void onFrame(int fps, Runnable tick);

    /**
     * Drops {@code tick} from both {@link #onMinute} and {@link #onSecond}. Optional: the host
     * also drops every subscription made while started when the surface stops.
     */
    default void cancelTicks(Runnable tick) {}

    /** The existing TV/design clock preference, shared with the visible clock on this surface. */
    default String clockFormat() {
        return TvOptions.clockFormat(android(),document(),screensaver()?"screensaver":"home");
    }

    /**
     * Bounded read-only access to a global snapshot delivered by the open desktop. Widgets use
     * this for native sources that the TV must never compute itself (computer hardware).
     */
    default String globalSetting(String key, int maxChars) {
        return null;
    }

    /** Package of the app last opened from this launcher (row tiles' {@code ON SCREEN}), or null. */
    default String lastForegroundPackage() {
        return null;
    }

    final class Font {
        public final Typeface typeface;
        public final float sizePx;
        /** Android letterSpacing (em). */
        public final float tracking;
        /** Line height multiplier. */
        public final float lineHeight;
        /** {@code none}, {@code upper} or {@code lower}. */
        public final String textCase;

        public Font(Typeface typeface, float sizePx, float tracking, float lineHeight, String textCase) {
            this.typeface = typeface;
            this.sizePx = sizePx;
            this.tracking = tracking;
            this.lineHeight = lineHeight;
            this.textCase = textCase == null ? "none" : textCase;
        }

        public String apply(String text) {
            if (text == null) return "";
            if ("upper".equals(textCase)) return text.toUpperCase(java.util.Locale.getDefault());
            if ("lower".equals(textCase)) return text.toLowerCase(java.util.Locale.getDefault());
            return text;
        }
    }

    final class Place {
        public final double latitude, longitude;
        public final String name;
        /** {@code celsius} or {@code fahrenheit}. */
        public final String units;

        public Place(double latitude, double longitude, String name, String units) {
            this.latitude = latitude;
            this.longitude = longitude;
            this.name = name;
            this.units = units;
        }
    }

    final class App {
        public final String packageName;
        public final String label;
        public final Drawable icon;
        /** TV banner art, or null. */
        public final Drawable banner;
        /** Dominant color of the banner/icon, opaque. */
        public final int color;

        public App(String packageName, String label, Drawable icon, Drawable banner, int color) {
            this.packageName = packageName;
            this.label = label;
            this.icon = icon;
            this.banner = banner;
            this.color = color;
        }
    }

    /** One item of an image source. Bitmap may be null for solid/gradient/sky sources. */
    interface SourceListener {
        void onItem(Bitmap bitmap, String title, String credit);
    }
}
