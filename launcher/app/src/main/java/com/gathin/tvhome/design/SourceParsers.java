package com.gathin.tvhome.design;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Response parsing for image sources. Plain Java (Gson) so it is tested on the JVM. */
final class SourceParsers {
    /** Width asked of Wikimedia's thumbnailer; 1920 is one of its standard buckets. */
    static final int WIKIMEDIA_WIDTH = 1920;
    private static final Pattern THUMB_WIDTH = Pattern.compile("/(\\d+)px-");

    /** One image of a source: where it is, and what a caption says about it. */
    static final class Item {
        final String url;
        final String title;
        final String credit;

        Item(String url, String title, String credit) {
            this.url = url;
            this.title = title == null ? "" : title;
            this.credit = credit == null ? "" : credit;
        }
    }

    private SourceParsers() {}

    /**
     * Wikimedia featured feed: {@code image.image.source} (or a screen-sized thumbnail of a very
     * large or non-raster original), title from the description, credit from the artist and license.
     */
    static Item wikimedia(String json) {
        try {
            JsonObject root = JsonParser.parseString(json).getAsJsonObject();
            JsonObject image = object(root, "image");
            if (image == null) return null;
            JsonObject original = object(image, "image");
            JsonObject thumbnail = object(image, "thumbnail");
            String source = original == null ? null : string(original, "source");
            int width = original == null ? 0 : integer(original, "width");
            String thumb = thumbnail == null ? null : string(thumbnail, "source");
            String url = source;
            boolean raster = source != null && isRasterName(source);
            if (thumb != null && (!raster || width > WIKIMEDIA_WIDTH)) url = resizeThumb(thumb, WIKIMEDIA_WIDTH);
            if (url == null || !DesignNet.isHttps(url)) return null;

            String title = text(object(image, "description"));
            if (title.isEmpty()) title = fileTitle(string(image, "title"));
            String artist = text(object(image, "artist"));
            JsonObject license = object(image, "license");
            String licenseType = license == null ? null : string(license, "type");
            String credit = artist;
            if (licenseType != null && !licenseType.isEmpty()) {
                credit = credit.isEmpty() ? licenseType : credit + " · " + licenseType;
            }
            return new Item(url, title, credit);
        } catch (RuntimeException e) {
            return null;
        }
    }

    /** A Commons thumbnail URL at another width: {@code .../640px-Name.jpg} → {@code .../1920px-Name.jpg}. */
    static String resizeThumb(String thumbUrl, int width) {
        Matcher m = THUMB_WIDTH.matcher(thumbUrl);
        if (!m.find()) return thumbUrl;
        return thumbUrl.substring(0, m.start()) + "/" + width + "px-" + thumbUrl.substring(m.end());
    }

    /** JSON photo feeds: {@code {"images":[...]}}, {@code {"items":[...]}} or a bare array. */
    static List<Item> jsonFeed(String json) {
        List<Item> out = new ArrayList<>();
        try {
            JsonElement root = JsonParser.parseString(json);
            JsonArray images = null;
            if (root.isJsonArray()) {
                images = root.getAsJsonArray();
            } else if (root.isJsonObject()) {
                JsonElement list = root.getAsJsonObject().get("images");
                if (list == null || !list.isJsonArray()) list = root.getAsJsonObject().get("items");
                if (list != null && list.isJsonArray()) images = list.getAsJsonArray();
            }
            if (images == null) return out;
            for (JsonElement entry : images) {
                if (entry.isJsonPrimitive()) {
                    String url = entry.getAsString();
                    if (DesignNet.isHttps(url)) out.add(new Item(url, "", ""));
                } else if (entry.isJsonObject()) {
                    JsonObject o = entry.getAsJsonObject();
                    String url = string(o, "image");
                    if (url == null) url = string(o, "url");
                    if (DesignNet.isHttps(url)) {
                        String credit = string(o, "credit");
                        out.add(new Item(url, string(o, "title"), credit == null ? string(o, "author") : credit));
                    }
                }
            }
        } catch (RuntimeException ignored) {
        }
        return out;
    }

    static boolean isRasterName(String url) {
        String path = url.toLowerCase(Locale.ROOT);
        int query = path.indexOf('?');
        if (query >= 0) path = path.substring(0, query);
        return path.endsWith(".jpg") || path.endsWith(".jpeg") || path.endsWith(".png") || path.endsWith(".webp");
    }

    /** {@code File:Some_name.jpg} → {@code Some name}. */
    static String fileTitle(String title) {
        if (title == null) return "";
        String t = title.startsWith("File:") ? title.substring(5) : title;
        int dot = t.lastIndexOf('.');
        if (dot > 0) t = t.substring(0, dot);
        return t.replace('_', ' ').trim();
    }

    private static String text(JsonObject o) {
        if (o == null) return "";
        String text = string(o, "text");
        return text == null ? "" : text.replaceAll("\\s+", " ").trim();
    }

    private static JsonObject object(JsonObject o, String key) {
        JsonElement v = o.get(key);
        return v != null && v.isJsonObject() ? v.getAsJsonObject() : null;
    }

    private static String string(JsonObject o, String key) {
        JsonElement v = o.get(key);
        return v != null && v.isJsonPrimitive() ? v.getAsString() : null;
    }

    private static int integer(JsonObject o, String key) {
        JsonElement v = o.get(key);
        try {
            return v != null && v.isJsonPrimitive() ? v.getAsInt() : 0;
        } catch (RuntimeException e) {
            return 0;
        }
    }
}
