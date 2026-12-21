package com.gathin.tvhome;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.os.Handler;
import android.os.Looper;
import android.util.Xml;
import android.widget.ImageView;

import org.json.JSONArray;
import org.json.JSONObject;
import org.xmlpull.v1.XmlPullParser;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.net.URLEncoder;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.function.Supplier;

/**
 * Screensaver backdrop: NASA APOD by default, or an explicitly configured image source.
 *
 * <p>APOD images come from NASA's public API. The Image and Video Library search remains a fallback
 * when APOD is unavailable or its results are unsuitable. The TV fetches images itself, so a PC
 * is not needed. Custom sources may have different license terms.
 *
 * <p>A session gets a pool of images, then walks the pool, downloading ahead so a slow connection
 * does not stall the rotation. NASA and feed manifests refresh twice daily; downloaded images are
 * downsampled and cached on disk.
 *
 * <p>The Image Library fallback selects landscape renditions that cover a 1080p frame and filters
 * out event and hardware titles. APOD and user-supplied photos use the same center-crop view.
 */
public class NasaBackdrop {

    private static final long MANIFEST_TTL_MS = 12 * 60 * 60 * 1000L;
    private static final int MAX_URLS = 120;          // a pool a 30s rotation takes an hour to lap
    private static final int KEEP_READY = 2;          // decoded bitmaps held ahead of the screen
    private static final int MAX_CACHED_FILES = 200;  // enough to hold the whole pool on disk
    // A rendition has to already cover a 1080p frame: anything smaller than the screen has to be
    // stretched, and stretching is what looks soft from across the room.
    private static final int MIN_SOURCE_WIDTH = 1920;
    private static final int MIN_SOURCE_HEIGHT = 1080;
    private static final int MAX_SOURCE_WIDTH = 4096;  // above this the download is not worth it
    private static final double MIN_ASPECT = 1.3;      // landscape, so a 16:9 screen barely crops it
    private static final int COVER_WIDTH = 1600;       // don't sample below this much width
    private static final int MAX_DECODED_WIDTH = 2560; // and never hold more than this many across
    private static final int MAX_SAMPLE = 8;

    /**
     * Whole words that mark a picture as an event, a chart or a piece of hardware rather than
     * something worth looking at across a room. Matched against the title only: descriptions run
     * long enough to say "patch" or "cover" in passing and would throw away real nebulas.
     */
    private static final String[] TITLE_BLOCKLIST = {
            "briefing", "celebration", "press", "interview", "conference", "media", "hearing",
            "remarks", "by the numbers", "infographic", "poster", "chart", "map", "graphic",
            "diagram", "logo", "patch", "plaque", "award", "ceremony", "dedication", "dedicate",
            "portrait", "team", "employee", "administrator", "director", "speaks", "tour",
            "visit", "student", "classroom", "social media", "signing", "anniversary", "exhibit",
            "display", "handout", "fact sheet", "timeline", "calendar", "cover", "book", "stamp",
            "coin", "medal", "trophy", "ribbon", "missile", "hardware", "engineer", "engineers",
            "technician", "inspecting", "cryocooler", "town hall", "revealed", "unveiling",
            "simulation", "prelaunch", "pre-launch", "clean room", "cleanroom", "sunshield",
            "astronaut", "astronauts", "integration", "update",
    };
    private static final int MAX_BYTES = 32 * 1024 * 1024;
    private static final int MAX_FEED_BYTES = 1024 * 1024;
    private static final long FADE_MS = 1200L;

    private final File cacheDir;
    private final File localBase;
    private final ImageView viewA;
    private final ImageView viewB;
    private final long intervalMs;
    private final BackdropConfig config;
    private final String[] queries;

    private final Handler handler = new Handler(Looper.getMainLooper());
    private final List<String> urls = new ArrayList<>();
    private final ArrayDeque<Bitmap> ready = new ArrayDeque<>();
    private final ApodPool apodPool = new ApodPool();

    private ExecutorService worker = newExecutor();
    private ImageView visible;      // the view currently opaque
    private ImageView hidden;       // the other half of the cross-fade
    private int cursor;
    private boolean running;
    private boolean showing;

    /** Counts one unsuccessful pass over APOD URLs before trying the Image Library once. */
    static final class ApodPool {
        private int remaining;

        void select(int size) {
            remaining = size;
        }

        boolean failed() {
            return remaining > 0 && --remaining == 0;
        }

        void succeeded() {
            remaining = 0;
        }
    }

    private final Runnable advance = new Runnable() {
        @Override
        public void run() {
            if (!running) return;
            Bitmap next;
            synchronized (ready) {
                next = ready.pollFirst();
            }
            if (next != null) show(next);
            refill();
            if (running) handler.postDelayed(this, intervalMs);
        }
    };

    NasaBackdrop(Context context, ImageView a, ImageView b, BackdropConfig config) {
        this.cacheDir = new File(context.getCacheDir(), "backdrop");
        this.localBase = context.getExternalFilesDir(null);
        this.viewA = a;
        this.viewB = b;
        this.visible = a;
        this.hidden = b;
        this.config = config;
        this.intervalMs = config.intervalMs;
        List<String> parsed = new ArrayList<>();
        for (String query : config.queriesCsv.split(",")) {
            String trimmed = query.trim();
            if (!trimmed.isEmpty()) parsed.add(trimmed);
        }
        this.queries = parsed.toArray(new String[0]);
    }

    private static ExecutorService newExecutor() {
        return Executors.newSingleThreadExecutor(runnable -> {
            Thread thread = new Thread(runnable, "remotif-backdrop");
            thread.setDaemon(true);
            return thread;
        });
    }

    private static int parseRgbaColor(String value) {
        if (value.matches("#[0-9A-Fa-f]{8}")) {
            // Theme document colors put alpha last; Android Color.parseColor expects it first.
            return Color.parseColor("#" + value.substring(7) + value.substring(1, 7));
        }
        if (value.matches("#[0-9A-Fa-f]{6}")) return Color.parseColor(value);
        throw new IllegalArgumentException("Invalid backdrop color");
    }

    // ---- lifecycle -----------------------------------------------------------------------------

    void start() {
        if (running) return;
        if ("solid".equals(config.source)) {
            try {
                viewA.setBackgroundColor(parseRgbaColor(config.color));
                viewA.setAlpha(1f);
            } catch (IllegalArgumentException ignored) {
                // The layout's black base remains visible for an invalid color.
            }
            return;
        }
        if (worker.isShutdown()) worker = newExecutor();
        running = true;
        cacheDir.mkdirs();
        submit(() -> {
            ensurePool();
            fill();
        });
        if (!"image".equals(config.source)) handler.postDelayed(advance, intervalMs);
    }

    void stop() {
        running = false;
        handler.removeCallbacks(advance);
        worker.shutdownNow();
        synchronized (ready) {
            ready.clear();
        }
    }

    // ---- pool of image urls --------------------------------------------------------------------

    private void ensurePool() {
        switch (config.source) {
            case "urls" -> {
                List<String> valid = new ArrayList<>();
                for (String url : config.urls) {
                    if (isWebUrl(url.trim())) valid.add(url.trim());
                }
                publish(valid);
            }
            case "feed" -> ensureTimedManifest(
                    new File(cacheDir, "manifest-feed-"
                            + Integer.toHexString(config.feedUrl.hashCode()) + ".json"),
                    () -> photoFeed(config.feedUrl));
            case "folder" -> publish(localFolder(config.folder));
            case "image" -> {
                String image = config.image;
                String local = isWebUrl(image) ? null : localFile(image);
                publish(isWebUrl(image) ? Collections.singletonList(image)
                        : local == null ? Collections.emptyList()
                                : Collections.singletonList(local));
            }
            default -> ensureNasaManifest();
        }
    }

    private void ensureNasaManifest() {
        File apodManifest = new File(cacheDir, "manifest-apod.json");
        List<String> cached = freshManifest(apodManifest);
        if (!cached.isEmpty()) {
            apodPool.select(cached.size());
            publish(cached);
            return;
        }
        List<String> apodImages = apod();
        if (!apodImages.isEmpty()) {
            apodPool.select(apodImages.size());
            publish(apodImages);
            writeManifest(apodManifest, apodImages);
            return;
        }

        ensureLibraryManifest();
    }

    private void ensureLibraryManifest() {
        apodPool.select(0);
        // APOD may be rate-limited, unavailable, or return unusable image bytes. Keep the old
        // NASA library path as a fallback, with its own cache so a later session can retry APOD.
        File libraryManifest = new File(cacheDir, "manifest-library.json");
        List<String> cached = freshManifest(libraryManifest);
        if (!cached.isEmpty()) {
            publish(cached);
            return;
        }
        List<String> found = new ArrayList<>();
        for (String query : queries) {
            if (!running) return;
            found.addAll(search(query));
        }
        if (found.isEmpty()) {
            // The previous Image Library pool also survives a network outage.
            publish(readManifest(libraryManifest));
            return;
        }
        Collections.shuffle(found);
        if (found.size() > MAX_URLS) found = new ArrayList<>(found.subList(0, MAX_URLS));
        publish(found);
        writeManifest(libraryManifest, found);
    }

    private void ensureTimedManifest(File manifest, Supplier<List<String>> fetch) {
        List<String> cached = freshManifest(manifest);
        if (!cached.isEmpty()) {
            publish(cached);
            return;
        }
        List<String> fetched = fetch.get();
        if (!fetched.isEmpty()) {
            Collections.shuffle(fetched);
            if (fetched.size() > MAX_URLS) fetched = new ArrayList<>(fetched.subList(0, MAX_URLS));
            publish(fetched);
            writeManifest(manifest, fetched);
        } else {
            publish(readManifest(manifest));
        }
    }

    private List<String> freshManifest(File file) {
        return file.isFile() && System.currentTimeMillis() - file.lastModified() < MANIFEST_TTL_MS
                ? readManifest(file) : Collections.emptyList();
    }

    /** NASA's random APOD response, limited to images with no stated third-party rights. */
    private List<String> apod() {
        byte[] body = httpGet("https://science.nasa.gov/wp-json/wp/v2/apod-basic/"
                        + "?api_key=DEMO_KEY&count=25",
                MAX_FEED_BYTES);
        List<String> found = new ArrayList<>();
        if (body == null) return found;
        try {
            String json = new String(body, "UTF-8");
            JSONArray entries = json.trim().startsWith("[")
                    ? new JSONArray(json) : new JSONArray().put(new JSONObject(json));
            for (int i = 0; i < entries.length(); i++) {
                JSONObject entry = entries.optJSONObject(i);
                if (entry == null || !"image".equals(entry.optString("media_type"))) continue;
                if (!entry.optString("copyright", "").trim().isEmpty()) continue;
                String credit = entry.optString("credit", "").trim();
                if (!credit.isEmpty() && !"NASA".equalsIgnoreCase(credit)) continue;
                String image = entry.optString("hdurl", "");
                if (!isImageUrl(image)) image = entry.optString("url", "");
                if (isImageUrl(image)) found.add(image);
            }
        } catch (Exception ignored) {
        }
        Collections.shuffle(found);
        return found;
    }

    /** JSON {"images":["https://..."]} or RSS/Atom image enclosures. */
    private List<String> photoFeed(String feedUrl) {
        List<String> found = new ArrayList<>();
        if (!isWebUrl(feedUrl)) return found;
        byte[] body = httpGet(feedUrl, MAX_FEED_BYTES);
        if (body == null) return found;
        try {
            String content = new String(body, "UTF-8").trim();
            if (content.startsWith("{") || content.startsWith("[")) {
                JSONArray images;
                if (content.startsWith("[")) {
                    images = new JSONArray(content);
                } else {
                    JSONObject root = new JSONObject(content);
                    images = root.optJSONArray("images");
                    if (images == null) images = root.optJSONArray("items");
                }
                for (int i = 0; images != null && i < images.length(); i++) {
                    Object item = images.opt(i);
                    String url = item instanceof JSONObject
                            ? ((JSONObject) item).optString("image", "") : String.valueOf(item);
                    if (isWebUrl(url)) found.add(url);
                }
            } else {
                XmlPullParser xml = Xml.newPullParser();
                xml.setInput(new ByteArrayInputStream(body), "UTF-8");
                int event;
                while ((event = xml.next()) != XmlPullParser.END_DOCUMENT) {
                    if (event != XmlPullParser.START_TAG) continue;
                    String tag = xml.getName();
                    if (!"enclosure".equals(tag) && !"content".equals(tag)
                            && !"link".equals(tag)) continue;
                    String url = xml.getAttributeValue(null,
                            "link".equals(tag) ? "href" : "url");
                    String type = xml.getAttributeValue(null, "type");
                    if (isWebUrl(url) && ((type != null && type.startsWith("image/"))
                            || isImageUrl(url))) found.add(url);
                }
            }
        } catch (Exception ignored) {
            return Collections.emptyList();
        }
        return found;
    }

    private List<String> localFolder(String relative) {
        File folder = withinLocalBase(relative);
        if (folder == null || !folder.isDirectory()) return Collections.emptyList();
        File[] files = folder.listFiles();
        if (files == null) return Collections.emptyList();
        List<String> found = new ArrayList<>();
        for (File file : files) {
            if (file.isFile() && file.length() > 0 && file.length() <= MAX_BYTES
                    && isImageName(file.getName())) {
                found.add("local:" + file.getAbsolutePath());
            }
        }
        Collections.shuffle(found);
        if (found.size() > MAX_URLS) return new ArrayList<>(found.subList(0, MAX_URLS));
        return found;
    }

    private String localFile(String relative) {
        File file = withinLocalBase(relative);
        return file != null && file.isFile() && file.length() > 0
                && file.length() <= MAX_BYTES && isImageName(file.getName())
                ? "local:" + file.getAbsolutePath() : null;
    }

    /** Local paths are confined to this app's external files directory, avoiding storage grants. */
    private File withinLocalBase(String relative) {
        if (localBase == null || relative == null || relative.trim().isEmpty()
                || new File(relative).isAbsolute()) return null;
        try {
            File base = localBase.getCanonicalFile();
            File path = new File(base, relative).getCanonicalFile();
            return path.getPath().startsWith(base.getPath() + File.separator) ? path : null;
        } catch (Exception e) {
            return null;
        }
    }

    private static boolean isImageName(String name) {
        String lower = name.toLowerCase(Locale.US);
        return lower.endsWith(".jpg") || lower.endsWith(".jpeg")
                || lower.endsWith(".png") || lower.endsWith(".webp");
    }

    private static boolean isWebUrl(String value) {
        if (value == null) return false;
        try {
            URL url = new URL(value);
            return ("https".equalsIgnoreCase(url.getProtocol())
                    || "http".equalsIgnoreCase(url.getProtocol()))
                    && !url.getHost().isEmpty();
        } catch (Exception e) {
            return false;
        }
    }

    private static boolean isImageUrl(String value) {
        if (!isWebUrl(value)) return false;
        try {
            return isImageName(new URL(value).getPath());
        } catch (Exception e) {
            return false;
        }
    }

    private void publish(List<String> list) {
        synchronized (urls) {
            urls.clear();
            urls.addAll(list);
            cursor = 0;
        }
    }

    /**
     * One Image Library search. Each item lists the renditions it actually has - and they differ:
     * plenty of assets ship no {@code ~large.jpg}, so the list is read rather than guessed at.
     * Keeps the largest landscape rendition that is neither oversized nor too small to look sharp
     * on a 1080p screen, and skips anything the title marks as an event, a chart or hardware.
     */
    private List<String> search(String query) {
        List<String> out = new ArrayList<>();
        byte[] body;
        try {
            body = httpGet("https://images-api.nasa.gov/search?media_type=image&q="
                    + URLEncoder.encode(query, "UTF-8"));
        } catch (Exception e) {
            return out;
        }
        if (body == null) return out;
        try {
            JSONObject collection = new JSONObject(new String(body, "UTF-8")).optJSONObject("collection");
            JSONArray items = collection == null ? null : collection.optJSONArray("items");
            for (int i = 0; items != null && i < items.length(); i++) {
                JSONObject item = items.optJSONObject(i);
                if (item == null || isDocumentation(item)) continue;
                String best = pickRendition(item.optJSONArray("links"));
                if (best != null) out.add(best);
            }
        } catch (Exception ignored) {
        }
        return out;
    }

    /** True when an item's title reads like a press event, a diagram, hardware or an archive scan. */
    public static boolean isDocumentation(JSONObject item) {
        JSONArray data = item.optJSONArray("data");
        JSONObject first = data == null ? null : data.optJSONObject(0);
        if (first == null) return false;
        String title = first.optString("title", "");
        if (isBareId(title)) return true;
        String lower = title.toLowerCase(Locale.US);
        for (String phrase : TITLE_BLOCKLIST) {
            if (mentions(lower, phrase)) return true;
        }
        return false;
    }

    /**
     * Kennedy and Ames archive scans arrive titled as nothing but their own file number - a long run
     * of "KSC-2009-1024" style press photos, with nothing to judge them by. Anything that is a
     * single unbroken token containing a digit is one of those.
     */
    private static boolean isBareId(String title) {
        if (title.indexOf(' ') >= 0) return false;
        for (int i = 0; i < title.length(); i++) {
            if (Character.isDigit(title.charAt(i))) return true;
        }
        return false;
    }

    /** {@code phrase} appearing in {@code text} as a whole word, the way \b matches. */
    private static boolean mentions(String text, String phrase) {
        int from = 0;
        while (true) {
            int at = text.indexOf(phrase, from);
            if (at < 0) return false;
            int end = at + phrase.length();
            boolean startsWord = at == 0 || !Character.isLetterOrDigit(text.charAt(at - 1));
            boolean endsWord = end == text.length() || !Character.isLetterOrDigit(text.charAt(end));
            if (startsWord && endsWord) return true;
            from = at + 1;
        }
    }

    /**
     * The widest rendition on offer that a 1080p frame can use as-is. Items differ in what they
     * publish, and some quote the full image's dimensions on a preview link, so previews are
     * skipped outright rather than trusted to a size check.
     */
    public static String pickRendition(JSONArray links) {
        String best = null;
        int bestWidth = 0;
        for (int i = 0; links != null && i < links.length(); i++) {
            JSONObject link = links.optJSONObject(i);
            if (link == null) continue;
            String render = link.optString("render", "");
            if ("video".equals(render) || "audio".equals(render)) continue;
            String href = link.optString("href", "");
            if (!href.endsWith(".jpg") && !href.endsWith(".jpeg") && !href.endsWith(".png")) continue;
            if (href.contains("~thumb.") || href.contains("~small.")) continue;
            int width = link.optInt("width", 0);
            int height = link.optInt("height", 0);
            if (width < MIN_SOURCE_WIDTH || height < MIN_SOURCE_HEIGHT) continue;
            if (width > MAX_SOURCE_WIDTH) continue;
            if ((double) width / height < MIN_ASPECT) continue;
            if (width > bestWidth) {
                bestWidth = width;
                best = href;
            }
        }
        return best;
    }

    private String takeUrl() {
        synchronized (urls) {
            if (urls.isEmpty()) return null;
            if (cursor >= urls.size()) {
                cursor = 0;
                Collections.shuffle(urls);      // a different order each lap through the pool
            }
            return urls.get(cursor++);
        }
    }

    // ---- download + rotation -------------------------------------------------------------------

    /** Worker thread: keeps a couple of decoded images waiting so the tick never has to block. */
    private void fill() {
        int attempts = 0;
        while (running && attempts < 6) {
            synchronized (ready) {
                if (ready.size() >= KEEP_READY) return;
            }
            attempts++;
            String url = takeUrl();
            if (url == null) return;
            Bitmap bitmap = download(url);
            if (!running) return;
            if (bitmap == null) {
                if (apodPool.failed()) {
                    // APOD metadata can contain valid URLs whose image bytes all fail to decode.
                    // Switch once, then give the Image Library its own bounded fill attempt.
                    ensureLibraryManifest();
                    attempts = 0;
                }
                continue;
            }
            apodPool.succeeded();
            synchronized (ready) {
                ready.addLast(bitmap);
            }
            handler.post(this::showIfBlank);
            if ("image".equals(config.source)) return;
        }
    }

    private void refill() {
        if (!running) return;
        submit(this::fill);
    }

    private void submit(Runnable task) {
        try {
            worker.submit(task);
        } catch (Exception ignored) {
            // Executor torn down between the running check and the submit.
        }
    }

    /** Shows the first image the moment it arrives rather than waiting out a tick on black. */
    private void showIfBlank() {
        if (!running || showing) return;
        Bitmap next;
        synchronized (ready) {
            next = ready.pollFirst();
        }
        if (next == null) return;
        show(next);
        // Give it a full interval instead of the remainder of the one already in flight.
        handler.removeCallbacks(advance);
        if (!"image".equals(config.source)) handler.postDelayed(advance, intervalMs);
        if (!"image".equals(config.source)) refill();
    }

    private void show(Bitmap bitmap) {
        ImageView incoming = showing ? hidden : visible;
        ImageView outgoing = showing ? visible : null;
        incoming.setImageBitmap(bitmap);
        incoming.setAlpha(0f);
        incoming.animate().alpha(1f).setDuration(FADE_MS).start();
        if (outgoing != null) {
            outgoing.animate().alpha(0f).setDuration(FADE_MS).start();
        }
        if (incoming != visible) {
            hidden = visible;
            visible = incoming;
        }
        showing = true;
    }

    // ---- fetching ------------------------------------------------------------------------------

    private Bitmap download(String url) {
        return decode(readBytes(url));
    }

    /**
     * Downsamples to something a 1080p screen can use without holding a 13 MB bitmap: halve while
     * the result would still be {@link #COVER_WIDTH} wide, then keep halving only while the frame
     * is still wider than {@link #MAX_DECODED_WIDTH}.
     */
    private static Bitmap decode(byte[] bytes) {
        if (bytes == null) return null;
        BitmapFactory.Options bounds = new BitmapFactory.Options();
        bounds.inJustDecodeBounds = true;
        BitmapFactory.decodeByteArray(bytes, 0, bytes.length, bounds);
        if (bounds.outWidth <= 0) return null;
        BitmapFactory.Options options = new BitmapFactory.Options();
        options.inSampleSize = 1;
        while (options.inSampleSize < MAX_SAMPLE) {
            int halved = bounds.outWidth / (options.inSampleSize * 2);
            if (halved < COVER_WIDTH
                    && bounds.outWidth / options.inSampleSize <= MAX_DECODED_WIDTH) {
                break;
            }
            options.inSampleSize *= 2;
        }
        try {
            return BitmapFactory.decodeByteArray(bytes, 0, bytes.length, options);
        } catch (OutOfMemoryError e) {
            return null;
        }
    }

    private byte[] readBytes(String url) {
        if (url.startsWith("local:")) {
            File file = new File(url.substring("local:".length()));
            return file.isFile() && file.length() <= MAX_BYTES ? readFile(file) : null;
        }
        if (!isWebUrl(url)) return null;
        File cached = cacheFile(url);
        if (cached.isFile() && cached.length() > 0) {
            byte[] local = readFile(cached);
            if (local != null) return local;
        }
        byte[] fresh = httpGet(url);
        if (fresh != null) {
            writeFile(cached, fresh);
            pruneCache();
        }
        return fresh;
    }

    private byte[] httpGet(String url) {
        return httpGet(url, MAX_BYTES);
    }

    private byte[] httpGet(String url, int limit) {
        if (!isWebUrl(url)) return null;
        HttpURLConnection conn = null;
        try {
            conn = (HttpURLConnection) new URL(url).openConnection();
            conn.setConnectTimeout(10_000);
            conn.setReadTimeout(30_000);
            conn.setInstanceFollowRedirects(true);
            conn.setRequestProperty("User-Agent", "tvhome-screensaver/1.0");
            if (conn.getResponseCode() != HttpURLConnection.HTTP_OK) return null;
            try (InputStream in = conn.getInputStream()) {
                ByteArrayOutputStream out = new ByteArrayOutputStream();
                byte[] buffer = new byte[16 * 1024];
                int read;
                while ((read = in.read(buffer)) != -1) {
                    out.write(buffer, 0, read);
                    if (out.size() > limit) return null;
                }
                return out.toByteArray();
            }
        } catch (Exception e) {
            return null;
        } finally {
            if (conn != null) conn.disconnect();
        }
    }

    // ---- disk cache ----------------------------------------------------------------------------

    private File cacheFile(String url) {
        return new File(cacheDir, "nasa-" + Integer.toHexString(url.hashCode()) + ".jpg");
    }

    private void pruneCache() {
        File[] files = cacheDir.listFiles((dir, name) -> name.startsWith("nasa-"));
        if (files == null || files.length <= MAX_CACHED_FILES) return;
        Arrays.sort(files, new Comparator<File>() {
            @Override
            public int compare(File a, File b) {
                return Long.compare(a.lastModified(), b.lastModified());
            }
        });
        for (int i = 0; i < files.length - MAX_CACHED_FILES; i++) {
            files[i].delete();
        }
    }

    private List<String> readManifest(File file) {
        List<String> out = new ArrayList<>();
        byte[] bytes = readFile(file);
        if (bytes == null) return out;
        try {
            JSONArray array = new JSONArray(new String(bytes, "UTF-8"));
            for (int i = 0; i < array.length(); i++) {
                String url = array.optString(i, "");
                if (!url.isEmpty()) out.add(url);
            }
        } catch (Exception ignored) {
        }
        return out;
    }

    private void writeManifest(File file, List<String> list) {
        JSONArray array = new JSONArray();
        for (String url : list) array.put(url);
        writeFile(file, array.toString().getBytes());
    }

    private static byte[] readFile(File file) {
        try (InputStream in = new FileInputStream(file)) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buffer = new byte[16 * 1024];
            int read;
            while ((read = in.read(buffer)) != -1) out.write(buffer, 0, read);
            return out.toByteArray();
        } catch (Exception e) {
            return null;
        }
    }

    private static void writeFile(File file, byte[] bytes) {
        try (OutputStream out = new FileOutputStream(file)) {
            out.write(bytes);
        } catch (Exception ignored) {
        }
    }
}
