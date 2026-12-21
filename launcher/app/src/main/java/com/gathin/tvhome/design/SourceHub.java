package com.gathin.tvhome.design;

import android.content.Context;
import android.graphics.Bitmap;
import android.os.Handler;
import android.util.Xml;

import com.gathin.tvhome.NasaBackdrop;
import com.gathin.tvhome.R;
import com.gathin.tvhome.core.doc.Source;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;

import org.json.JSONArray;
import org.json.JSONObject;
import org.xmlpull.v1.XmlPullParser;

import java.io.StringReader;
import java.net.URLEncoder;
import java.time.LocalDate;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.Executor;

/**
 * One fetch pipeline per {@code sources[]} id (docs/designs.md "Backgrounds and sources"). The
 * background layer and image/caption widgets subscribe to the same pipeline, so each image is
 * downloaded, decoded and rotated once. Manifests and images use the shared file cache.
 *
 * <p>Color sources (solid, gradient, sky) deliver a single empty item; their drawing belongs to
 * the background layer.
 */
final class SourceHub {
    private static final long MANIFEST_TTL_MS = 12 * 60 * 60 * 1000L;
    private static final long RETRY_MS = 5 * 60 * 1000L;
    private static final int MAX_ITEMS = 120;
    private static final int WIKIMEDIA_DAYS = 14;

    private final Context context;
    private final DesignNet net;
    private final Executor io;
    private final Handler main;
    private final int imageWidth;
    private final Map<String, Source> definitions = new HashMap<>();
    private final Map<String, Feed> feeds = new HashMap<>();
    private boolean running;

    SourceHub(Context context, List<Source> sources, Executor io, Handler main, int imageWidth) {
        this.context = context;
        this.net = DesignNet.get(context);
        this.io = io;
        this.main = main;
        this.imageWidth = imageWidth;
        for (Source source : sources) definitions.put(source.id(), source);
    }

    Source definition(String id) {
        return id == null ? null : definitions.get(id);
    }

    /** Main thread. An unknown id that is an HTTPS URL is treated as a one-image source. */
    void observe(String id, DesignContext.SourceListener listener) {
        if (id == null || listener == null) return;
        Feed feed = feeds.get(id);
        if (feed == null) {
            Source source = definitions.get(id);
            String type;
            if (source != null) {
                type = source.typeName().toLowerCase(Locale.ROOT);
            } else if (DesignNet.isHttps(id)) {
                type = "url";
            } else {
                return;
            }
            feed = new Feed(id, type, source);
            feeds.put(id, feed);
            if (running) feed.start();
        }
        feed.listeners.add(listener);
        if (feed.currentReady) listener.onItem(feed.bitmap, feed.title, feed.credit);
    }

    void start() {
        running = true;
        for (Feed feed : feeds.values()) feed.start();
    }

    void stop() {
        running = false;
        for (Feed feed : feeds.values()) feed.stop();
    }

    // ---- one source ---------------------------------------------------------------------------

    private final class Feed {
        final String id;
        final String type;
        final Source source;
        final List<DesignContext.SourceListener> listeners = new ArrayList<>();
        final long intervalMs;

        List<SourceParsers.Item> items = Collections.emptyList();
        int cursor;
        boolean currentReady;
        Bitmap bitmap;
        String title = "";
        String credit = "";
        /** The next image, decoded ahead so a rotation never waits on the network. */
        SourceParsers.Item nextItem;
        Bitmap nextBitmap;
        boolean loading;
        volatile int generation;

        private final Runnable advance = this::advance;
        private final Runnable retry = this::load;

        Feed(String id, String type, Source source) {
            this.id = id;
            this.type = type;
            this.source = source;
            long seconds = source == null ? 0 : Math.round(number(source, "intervalSeconds", 0));
            this.intervalMs = Math.max(15, seconds == 0 ? 60 : seconds) * 1000L;
        }

        boolean colorOnly() {
            return type.equals("solid") || type.equals("gradient") || type.equals("sky");
        }

        boolean rotates() {
            return !type.equals("image") && !type.equals("url");
        }

        void start() {
            generation++;
            if (colorOnly()) {
                publish(null, null);
                return;
            }
            if (items.isEmpty()) {
                load();
            } else if (rotates()) {
                main.postDelayed(advance, intervalMs);
            }
        }

        void stop() {
            generation++;
            loading = false;
            main.removeCallbacks(advance);
            main.removeCallbacks(retry);
        }

        /** Builds the manifest, then shows its first image that decodes. */
        void load() {
            if (loading) return;
            loading = true;
            final int gen = generation;
            submit(() -> {
                List<SourceParsers.Item> manifest = manifest(gen);
                if (manifest.isEmpty()) {
                    post(gen, () -> {
                        loading = false;
                        main.postDelayed(retry, RETRY_MS);
                    });
                    return;
                }
                Loaded first = fetchNext(manifest, 0, gen);
                post(gen, () -> {
                    loading = false;
                    items = manifest;
                    if (first == null) {
                        main.postDelayed(retry, RETRY_MS);
                        return;
                    }
                    cursor = first.nextCursor;
                    publish(first.item, first.bitmap);
                    if (rotates()) {
                        main.postDelayed(advance, intervalMs);
                        prefetch();
                    }
                });
            });
        }

        void advance() {
            if (!running) return;
            if (nextBitmap != null) {
                publish(nextItem, nextBitmap);
                nextItem = null;
                nextBitmap = null;
            }
            main.postDelayed(advance, intervalMs);
            prefetch();
        }

        void prefetch() {
            if (items.size() < 2 || loading) return;
            loading = true;
            final int gen = generation;
            final List<SourceParsers.Item> manifest = items;
            final int from = cursor;
            submit(() -> {
                Loaded next = fetchNext(manifest, from, gen);
                post(gen, () -> {
                    loading = false;
                    if (next == null) return;
                    cursor = next.nextCursor;
                    nextItem = next.item;
                    nextBitmap = next.bitmap;
                });
            });
        }

        /** Worker: the first decodable image at or after {@code from}, trying a few. */
        Loaded fetchNext(List<SourceParsers.Item> manifest, int from, int gen) {
            for (int attempt = 0; attempt < Math.min(6, manifest.size()); attempt++) {
                if (gen != generation) return null;
                int index = (from + attempt) % manifest.size();
                SourceParsers.Item item = manifest.get(index);
                Bitmap bmp = net.fetchBitmap(item.url, imageWidth, null);
                if (bmp != null) return new Loaded(item, bmp, (index + 1) % manifest.size());
            }
            return null;
        }

        void publish(SourceParsers.Item item, Bitmap bmp) {
            currentReady = true;
            bitmap = bmp;
            title = item == null ? "" : item.title;
            credit = item == null ? "" : item.credit;
            for (DesignContext.SourceListener listener : new ArrayList<>(listeners)) {
                try {
                    listener.onItem(bitmap, title, credit);
                } catch (RuntimeException e) {
                    android.util.Log.w("SourceHub", "source listener failed for " + id, e);
                }
            }
        }

        void post(int gen, Runnable task) {
            main.post(() -> {
                if (gen == generation) task.run();
            });
        }

        // ---- manifests (worker) ---------------------------------------------------------------

        List<SourceParsers.Item> manifest(int gen) {
            List<SourceParsers.Item> out;
            switch (type) {
                case "nasa" -> out = nasa(gen);
                case "wikimedia" -> out = wikimedia(gen);
                case "urls" -> {
                    out = new ArrayList<>();
                    for (String url : strings(source, "urls")) {
                        if (DesignNet.isHttps(url)) out.add(new SourceParsers.Item(url.trim(), "", ""));
                    }
                }
                case "feed" -> out = feed(string(source, "feedUrl"));
                case "image" -> {
                    String url = string(source, "url");
                    out = DesignNet.isHttps(url)
                            ? Collections.singletonList(new SourceParsers.Item(url.trim(), "", ""))
                            : Collections.emptyList();
                }
                case "url" -> out = Collections.singletonList(new SourceParsers.Item(id, "", ""));
                default -> out = Collections.emptyList();
            }
            return out.size() > MAX_ITEMS ? new ArrayList<>(out.subList(0, MAX_ITEMS)) : out;
        }

        /** Commons Picture of the Day for today and the 13 days before it. */
        List<SourceParsers.Item> wikimedia(int gen) {
            List<SourceParsers.Item> out = new ArrayList<>();
            LocalDate today = LocalDate.now();
            for (int back = 0; back < WIKIMEDIA_DAYS && gen == generation; back++) {
                LocalDate day = today.minusDays(back);
                String path = String.format(Locale.ROOT, "%04d/%02d/%02d",
                        day.getYear(), day.getMonthValue(), day.getDayOfMonth());
                // Past days never change; today's entry may appear later in the day.
                long maxAge = back == 0 ? 3 * 60 * 60 * 1000L : 30L * 24 * 60 * 60 * 1000L;
                String body = net.fetch("https://api.wikimedia.org/feed/v1/wikipedia/en/featured/" + path,
                        maxAge, "wm-featured-" + path.replace('/', '-'));
                SourceParsers.Item item = body == null ? null : SourceParsers.wikimedia(body);
                if (item != null) out.add(item);
                // Show today's picture as soon as it is known; older days fill in behind it.
                if (back == 0 && !out.isEmpty()) {
                    List<SourceParsers.Item> rest = new ArrayList<>(out);
                    submit(() -> extendWikimedia(rest, today, gen));
                    return out;
                }
            }
            return out;
        }

        void extendWikimedia(List<SourceParsers.Item> start, LocalDate today, int gen) {
            List<SourceParsers.Item> out = new ArrayList<>(start);
            for (int back = 1; back < WIKIMEDIA_DAYS && gen == generation; back++) {
                LocalDate day = today.minusDays(back);
                String path = String.format(Locale.ROOT, "%04d/%02d/%02d",
                        day.getYear(), day.getMonthValue(), day.getDayOfMonth());
                String body = net.fetch("https://api.wikimedia.org/feed/v1/wikipedia/en/featured/" + path,
                        30L * 24 * 60 * 60 * 1000L, "wm-featured-" + path.replace('/', '-'));
                SourceParsers.Item item = body == null ? null : SourceParsers.wikimedia(body);
                if (item != null) out.add(item);
            }
            post(gen, () -> {
                if (out.size() > items.size()) items = out;
                if (rotates() && nextBitmap == null) prefetch();
            });
        }

        /** APOD (public-domain entries only, as the native screensaver), then the Image Library. */
        List<SourceParsers.Item> nasa(int gen) {
            List<SourceParsers.Item> out = new ArrayList<>();
            String body = net.fetch("https://science.nasa.gov/wp-json/wp/v2/apod-basic/?api_key=DEMO_KEY&count=25",
                    MANIFEST_TTL_MS, "nasa-apod");
            try {
                if (body != null) {
                    String json = body.trim();
                    JSONArray entries = json.startsWith("[") ? new JSONArray(json) : new JSONArray().put(new JSONObject(json));
                    for (int i = 0; i < entries.length(); i++) {
                        JSONObject entry = entries.optJSONObject(i);
                        if (entry == null || !"image".equals(entry.optString("media_type"))) continue;
                        if (!entry.optString("copyright", "").trim().isEmpty()) continue;
                        String credit = entry.optString("credit", "").trim();
                        if (!credit.isEmpty() && !"NASA".equalsIgnoreCase(credit)) continue;
                        String image = entry.optString("hdurl", "");
                        if (!DesignNet.isHttps(image) || !SourceParsers.isRasterName(image)) image = entry.optString("url", "");
                        if (DesignNet.isHttps(image) && SourceParsers.isRasterName(image)) {
                            out.add(new SourceParsers.Item(image, entry.optString("title", "").trim(),
                                    "NASA · Astronomy Picture of the Day"));
                        }
                    }
                }
            } catch (Exception ignored) {
            }
            Collections.shuffle(out);
            if (out.size() >= 8) return out;

            List<String> queries = strings(source, "queries");
            if (queries.isEmpty()) {
                for (String q : context.getString(R.string.backdrop_queries).split(",")) {
                    if (!q.trim().isEmpty()) queries.add(q.trim());
                }
            }
            List<SourceParsers.Item> library = new ArrayList<>();
            for (String query : queries) {
                if (gen != generation) break;
                try {
                    String result = net.fetch("https://images-api.nasa.gov/search?media_type=image&q="
                            + URLEncoder.encode(query, "UTF-8"), MANIFEST_TTL_MS, null);
                    if (result == null) continue;
                    JSONObject collection = new JSONObject(result).optJSONObject("collection");
                    JSONArray found = collection == null ? null : collection.optJSONArray("items");
                    for (int i = 0; found != null && i < found.length(); i++) {
                        JSONObject item = found.optJSONObject(i);
                        if (item == null || NasaBackdrop.isDocumentation(item)) continue;
                        String best = NasaBackdrop.pickRendition(item.optJSONArray("links"));
                        if (best == null || !DesignNet.isHttps(best)) continue;
                        JSONArray data = item.optJSONArray("data");
                        JSONObject first = data == null ? null : data.optJSONObject(0);
                        String title = first == null ? "" : first.optString("title", "").trim();
                        String center = first == null ? "" : first.optString("center", "").trim();
                        String by = first == null ? "" : first.optString("photographer",
                                first.optString("secondary_creator", "")).trim();
                        String credit = by.isEmpty() ? (center.isEmpty() ? "NASA" : "NASA " + center) : by + " · NASA";
                        library.add(new SourceParsers.Item(best, title, credit));
                    }
                } catch (Exception ignored) {
                }
            }
            Collections.shuffle(library);
            out.addAll(library);
            return out;
        }

        /** JSON image feeds or RSS/Atom image enclosures. */
        List<SourceParsers.Item> feed(String feedUrl) {
            if (!DesignNet.isHttps(feedUrl)) return Collections.emptyList();
            String body = net.fetch(feedUrl, MANIFEST_TTL_MS, null);
            if (body == null) return Collections.emptyList();
            String content = body.trim();
            if (content.startsWith("{") || content.startsWith("[")) return SourceParsers.jsonFeed(content);
            List<SourceParsers.Item> out = new ArrayList<>();
            try {
                XmlPullParser xml = Xml.newPullParser();
                xml.setInput(new StringReader(content));
                String title = "";
                boolean inTitle = false;
                int event;
                while ((event = xml.next()) != XmlPullParser.END_DOCUMENT) {
                    if (event == XmlPullParser.START_TAG) {
                        String tag = xml.getName();
                        if ("item".equals(tag) || "entry".equals(tag)) title = "";
                        inTitle = "title".equals(tag);
                        if (!"enclosure".equals(tag) && !"content".equals(tag) && !"link".equals(tag)) continue;
                        String url = xml.getAttributeValue(null, "link".equals(tag) ? "href" : "url");
                        String mime = xml.getAttributeValue(null, "type");
                        if (DesignNet.isHttps(url) && ((mime != null && mime.startsWith("image/"))
                                || SourceParsers.isRasterName(url))) {
                            out.add(new SourceParsers.Item(url, title, ""));
                        }
                    } else if (event == XmlPullParser.TEXT && inTitle) {
                        title = xml.getText().trim();
                    } else if (event == XmlPullParser.END_TAG) {
                        inTitle = false;
                    }
                }
            } catch (Exception ignored) {
            }
            Collections.shuffle(out);
            return out;
        }
    }

    private static final class Loaded {
        final SourceParsers.Item item;
        final Bitmap bitmap;
        final int nextCursor;

        Loaded(SourceParsers.Item item, Bitmap bitmap, int nextCursor) {
            this.item = item;
            this.bitmap = bitmap;
            this.nextCursor = nextCursor;
        }
    }

    private void submit(Runnable task) {
        try {
            io.execute(task);
        } catch (RuntimeException ignored) {
            // The host is shutting down.
        }
    }

    // ---- source fields ------------------------------------------------------------------------

    static String string(Source source, String key) {
        if (source == null) return null;
        JsonElement v = source.extra().get(key);
        return v != null && v.isJsonPrimitive() ? v.getAsString() : null;
    }

    static double number(Source source, String key, double fallback) {
        if (source == null) return fallback;
        JsonElement v = source.extra().get(key);
        try {
            return v != null && v.isJsonPrimitive() ? v.getAsDouble() : fallback;
        } catch (RuntimeException e) {
            return fallback;
        }
    }

    static List<String> strings(Source source, String key) {
        List<String> out = new ArrayList<>();
        if (source == null) return out;
        JsonElement v = source.extra().get(key);
        if (v == null || !v.isJsonArray()) return out;
        for (JsonElement item : (JsonArray) v) if (item.isJsonPrimitive()) out.add(item.getAsString());
        return out;
    }
}
