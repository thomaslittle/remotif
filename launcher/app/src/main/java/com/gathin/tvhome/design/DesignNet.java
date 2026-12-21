package com.gathin.tvhome.design;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.util.LruCache;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.Comparator;

/**
 * Network and disk for design widgets and sources (docs/designs.md "Data rules"): HTTPS only,
 * 10 s timeouts, no credentials, a file cache in the app's files dir and the last good copy on
 * failure. One instance per process so Home and the screensaver share decoded images.
 * Every method here blocks: worker threads only.
 */
public final class DesignNet {
    static final String USER_AGENT = "Remotif/5 (TV launcher)";
    private static final int TIMEOUT_MS = 10_000;
    private static final int MAX_TEXT_BYTES = 4 * 1024 * 1024;
    private static final int MAX_IMAGE_BYTES = 32 * 1024 * 1024;
    private static final int MAX_IMAGE_FILES = 160;
    /** Last-good images for rotating sources; a 4 GB TV cannot spare more (was 200 MiB). */
    private static final long MAX_IMAGE_DISK = 64L * 1024 * 1024;
    private static final int MAX_TEXT_FILES = 400;
    /** Text had a file count but no byte ceiling; 400 × 4 MiB could reach 1.6 GB. */
    private static final long MAX_TEXT_DISK = 16L * 1024 * 1024;

    private static DesignNet instance;

    private final File textDir;
    private final com.gathin.tvhome.core.feed.FeedDisk feeds;
    private final File imageDir;
    /** Small immutable binary products (NOAA GLM netCDF frames), bounded by file count and bytes. */
    private final File binaryDir;
    private static final int MAX_BINARY_FILES = 24;
    private static final long MAX_BINARY_DISK = 8L * 1024 * 1024;
    /** Decoded bitmaps by cache key and width; a handful of full-screen frames. */
    private final LruCache<String, Bitmap> memory = new LruCache<String, Bitmap>(64 * 1024 * 1024) {
        @Override
        protected int sizeOf(String key, Bitmap value) {
            return value.getAllocationByteCount();
        }
    };

    private DesignNet(Context context) {
        File base = new File(context.getFilesDir(), "design-cache");
        textDir = new File(base, "text");
        imageDir = new File(base, "images");
        binaryDir = new File(base, "binary");
        feeds=new com.gathin.tvhome.core.feed.FeedDisk(textDir,(url,tag)-> {
            String[] etag={tag};byte[] body=get(url,MAX_TEXT_BYTES,etag);
            return body==null?null:new com.gathin.tvhome.core.feed.FeedDisk.Reply(body,body==NOT_MODIFIED,etag[0]);
        },System::currentTimeMillis);
    }

    static synchronized DesignNet get(Context context) {
        if (instance == null) instance = new DesignNet(context.getApplicationContext());
        return instance;
    }

    /** Legacy blocking callers still share the same checked disk snapshot. */
    String fetch(String url,long maxAgeMs,String cacheKey) {
        var cached=readSnapshot(url,cacheKey);
        if ("fresh".equals(cached.state(System.currentTimeMillis(),maxAgeMs))) return cached.body;
        return refreshSnapshot(url,cacheKey,body->body!=null && !body.trim().isEmpty()).body;
    }

    com.gathin.tvhome.core.feed.FeedStore.Snapshot readSnapshot(String url,String key) {return feeds.read(url,key);}
    com.gathin.tvhome.core.feed.FeedStore.Snapshot refreshSnapshot(String url,String key,java.util.function.Predicate<String> valid) {
        return refreshSnapshot(url,key,0,valid);
    }
    com.gathin.tvhome.core.feed.FeedStore.Snapshot refreshSnapshot(String url,String key,long interval,java.util.function.Predicate<String> valid) {
        var result=feeds.refresh(url,key,valid,interval);prune(textDir,MAX_TEXT_FILES,MAX_TEXT_DISK);return result;
    }

    /** See {@link DesignContext#fetchBitmap}. */
    Bitmap fetchBitmap(String url, int maxWidthPx, String cacheKey) {
        if (url == null) return null;
        int width = Math.max(64, Math.min(3840, maxWidthPx));
        String name = fileName(cacheKey, url);
        String memoryKey = name + "@" + width;
        Bitmap hit = memory.get(memoryKey);
        if (hit != null) return hit;
        imageDir.mkdirs();
        File file = new File(imageDir, name);
        if (!(file.isFile() && file.length() > 0)) {
            if (!download(url, file)) return null;
            prune(imageDir, MAX_IMAGE_FILES, MAX_IMAGE_DISK);
        } else {
            file.setLastModified(System.currentTimeMillis());
        }
        Bitmap bitmap = decode(file, width);
        if (bitmap == null) {
            file.delete();
            return null;
        }
        memory.put(memoryKey, bitmap);
        return bitmap;
    }

    /** See {@link DesignContext#fetchBytes}. */
    byte[] fetchBytes(String url, long maxAgeMs, int maxBytes, String cacheKey) {
        if (!isHttps(url)) return null;
        int limit = Math.max(1024, Math.min(maxBytes, MAX_TEXT_BYTES));
        binaryDir.mkdirs();
        File file = new File(binaryDir, fileName(cacheKey, url));
        long now = System.currentTimeMillis();
        if (file.isFile() && file.length() > 0 && file.length() <= limit
                && now >= file.lastModified() && now - file.lastModified() <= maxAgeMs) {
            byte[] hit = readFile(file);
            if (hit != null) return hit;
        }
        byte[] body = get(url, limit, new String[]{null});
        if (body == null || body == NOT_MODIFIED || body.length == 0) return null;
        writeAtomically(file, body);
        prune(binaryDir, MAX_BINARY_FILES, MAX_BINARY_DISK);
        return body;
    }

    // ---- http ---------------------------------------------------------------------------------

    /**
     * Opens a validated public HTTPS image as a memory-only stream. No cache, history or source
     * logging; the caller owns the stream, must bound the bytes and must close it. Closing the
     * stream disconnects the request so media cancellation releases the socket.
     * Worker threads only.
     */
    public static InputStream openPublicImage(String url) throws java.io.IOException {
        return openPublicImage(url, MAX_IMAGE_BYTES);
    }

    /** Same memory-only stream with an explicit caller/cancellation byte ceiling. */
    public static InputStream openPublicImage(String url, int maxBytes) throws java.io.IOException {
        final int limit = Math.max(1, Math.min(maxBytes, MAX_IMAGE_BYTES));
        HttpURLConnection connection = null;
        try {
            connection = open(url);
            if (connection.getResponseCode() != HttpURLConnection.HTTP_OK) {
                throw new java.io.IOException("Image unavailable");
            }
            final HttpURLConnection checked = connection;
            return new java.io.FilterInputStream(connection.getInputStream()) {
                private long total;
                private void spend(int count) throws java.io.IOException {
                    total += count;
                    if (total > limit) throw new java.io.IOException("Image too large");
                }
                @Override public int read() throws java.io.IOException {
                    int value = super.read();
                    if (value >= 0) spend(1);
                    return value;
                }
                @Override public int read(byte[] buffer, int offset, int length) throws java.io.IOException {
                    int count = super.read(buffer, offset, length);
                    if (count > 0) spend(count);
                    return count;
                }
                @Override public void close() throws java.io.IOException {
                    try { super.close(); } finally { checked.disconnect(); }
                }
            };
        } catch (Exception failure) {
            if (connection != null) connection.disconnect();
            // Never include the source URL, userinfo or provider error in this message.
            throw new java.io.IOException("Image unavailable");
        }
    }

    /** Testable URL gate; the actual opener still rechecks every redirect hop. */
    static boolean isSafePublicUrl(String url) {
        try {
            URL parsed = new URL(url == null ? "" : url.trim());
            return "https".equalsIgnoreCase(parsed.getProtocol())
                    && parsed.getUserInfo() == null && isPublicHost(parsed.getHost());
        } catch (Exception invalid) {
            return false;
        }
    }

    static boolean isHttps(String url) {
        if (url == null) return false;
        try {
            URL parsed = new URL(url.trim());
            return "https".equalsIgnoreCase(parsed.getProtocol()) && !parsed.getHost().isEmpty();
        } catch (Exception e) {
            android.util.Log.w("DesignNet", "image failed " + url + ": " + e);
            return false;
        }
    }

    /** Opens the real connection; replaced only by the package-private failure test. */
    interface Connector {
        HttpURLConnection open(URL url) throws java.io.IOException;
    }

    static volatile Connector connector = url -> (HttpURLConnection) url.openConnection();

    /**
     * Opens {@code url}, following up to three redirects by hand so every hop is checked: HTTPS
     * only, and only public hosts. A design is authored by an agent or a person, so a URL in it must
     * never reach this TV's LAN, loopback or link-local addresses (no probing the router, other
     * devices or the launcher's own companion server).
     *
     * <p>Ownership of the returned connection transfers to the caller only on success. Every other
     * exit, including {@code getResponseCode()} throwing, disconnects the connection this method
     * created so a failed request cannot hold its socket.
     */
    static HttpURLConnection open(String url) throws Exception {
        return open(url, null);
    }

    private static HttpURLConnection open(String url, String ifNoneMatch) throws Exception {
        String current = url.trim();
        for (int hop = 0; hop < 4; hop++) {
            URL parsed = new URL(current);
            if (!"https".equalsIgnoreCase(parsed.getProtocol()) || parsed.getUserInfo() != null
                    || !isPublicHost(parsed.getHost())) {
                throw new java.io.IOException("refused: only https URLs on public hosts are fetched");
            }
            HttpURLConnection conn = connector.open(parsed);
            try {
                conn.setConnectTimeout(TIMEOUT_MS);
                conn.setReadTimeout(TIMEOUT_MS);
                conn.setInstanceFollowRedirects(false);
                conn.setRequestProperty("User-Agent", USER_AGENT);
                if (ifNoneMatch != null) conn.setRequestProperty("If-None-Match", ifNoneMatch);
                int code = conn.getResponseCode();
                if (code == 301 || code == 302 || code == 303 || code == 307 || code == 308) {
                    String location = conn.getHeaderField("Location");
                    if (location == null || location.isEmpty()) throw new java.io.IOException("redirect without a location");
                    current = new URL(parsed, location).toString();
                    conn.disconnect();
                    continue;
                }
                return conn;
            } catch (Exception failure) {
                conn.disconnect();
                throw failure;
            }
        }
        throw new java.io.IOException("too many redirects");
    }

    /** True when every address {@code host} resolves to is routable on the public internet. */
    static boolean isPublicHost(String host) {
        if (host == null || host.isEmpty()) return false;
        try {
            for (java.net.InetAddress a : java.net.InetAddress.getAllByName(host)) {
                if (a.isAnyLocalAddress() || a.isLoopbackAddress() || a.isLinkLocalAddress()
                        || a.isSiteLocalAddress() || a.isMulticastAddress()) {
                    return false;
                }
                byte[] b = a.getAddress();
                if (b.length == 4 && (b[0] & 0xFF) == 100 && (b[1] & 0xC0) == 0x40) return false; // 100.64.0.0/10
                if (b.length == 16 && (b[0] & 0xFE) == 0xFC) return false; // fc00::/7 unique local
            }
            return true;
        } catch (java.net.UnknownHostException e) {
            return false;
        }
    }

    /** {@link #get}'s answer when the server says the copy whose ETag was sent is still current. */
    private static final byte[] NOT_MODIFIED = new byte[0];

    /**
     * GETs {@code url}. {@code etag[0]} holds the cached copy's ETag (or null) going in and the
     * response's ETag coming out; a 304 answers {@link #NOT_MODIFIED}.
     */
    private static byte[] get(String url, int limit, String[] etag) {
        if (!isHttps(url)) return null;
        HttpURLConnection conn = null;
        try {
            conn = open(url, etag[0]);
            int code = conn.getResponseCode();
            if (code == HttpURLConnection.HTTP_NOT_MODIFIED && etag[0] != null) return NOT_MODIFIED;
            etag[0] = conn.getHeaderField("ETag");
            if (code != HttpURLConnection.HTTP_OK) {
                android.util.Log.w("DesignNet", "GET " + code + " " + url);
                return null;
            }
            try (InputStream in = conn.getInputStream()) {
                ByteArrayOutputStream out = new ByteArrayOutputStream();
                byte[] buffer = new byte[16 * 1024];
                int read;
                while ((read = in.read(buffer)) != -1) {
                    out.write(buffer, 0, read);
                    if (out.size() > limit) return null;
                    if (Thread.currentThread().isInterrupted()) return null;
                }
                return out.toByteArray();
            }
        } catch (Exception e) {
            android.util.Log.w("DesignNet", "GET failed " + url + ": " + e);
            return null;
        } finally {
            if (conn != null) conn.disconnect();
        }
    }

    /** Streams an image straight to its cache file so large originals never sit in memory. */
    private static boolean download(String url, File file) {
        if (!isHttps(url)) return false;
        File temp = uniqueTemp(file, ".part");
        HttpURLConnection conn = null;
        try {
            conn = open(url);
            int code = conn.getResponseCode();
            if (code != HttpURLConnection.HTTP_OK) {
                android.util.Log.w("DesignNet", "image " + code + " " + url);
                return false;
            }
            long total = 0;
            try (InputStream in = conn.getInputStream(); OutputStream out = new FileOutputStream(temp)) {
                byte[] buffer = new byte[32 * 1024];
                int read;
                while ((read = in.read(buffer)) != -1) {
                    total += read;
                    if (total > MAX_IMAGE_BYTES || Thread.currentThread().isInterrupted()) return false;
                    out.write(buffer, 0, read);
                }
            }
            return total > 0 && temp.renameTo(file);
        } catch (Exception e) {
            return false;
        } finally {
            if (conn != null) conn.disconnect();
            temp.delete();
        }
    }

    /** Powers-of-two sampling down to about the requested width, then an exact scale. */
    private static Bitmap decode(File file, int maxWidth) {
        BitmapFactory.Options bounds = new BitmapFactory.Options();
        bounds.inJustDecodeBounds = true;
        BitmapFactory.decodeFile(file.getPath(), bounds);
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null;
        BitmapFactory.Options options = new BitmapFactory.Options();
        options.inSampleSize = 1;
        while (bounds.outWidth / (options.inSampleSize * 2) >= maxWidth && options.inSampleSize < 32) {
            options.inSampleSize *= 2;
        }
        try {
            Bitmap decoded = BitmapFactory.decodeFile(file.getPath(), options);
            if (decoded == null) return null;
            if (decoded.getWidth() > maxWidth * 1.25f) {
                int h = Math.max(1, Math.round(decoded.getHeight() * (maxWidth / (float) decoded.getWidth())));
                Bitmap scaled = Bitmap.createScaledBitmap(decoded, maxWidth, h, true);
                if (scaled != decoded) decoded.recycle();
                decoded = scaled;
            }
            decoded.prepareToDraw();
            return decoded;
        } catch (OutOfMemoryError e) {
            return null;
        }
    }

    // ---- files --------------------------------------------------------------------------------

    /** Cache keys become safe file names; long or missing keys are hashed with the URL. */
    static String fileName(String cacheKey, String url) {
        String key = cacheKey == null || cacheKey.trim().isEmpty() ? null : cacheKey.trim();
        if (key != null && key.length() <= 80 && key.matches("[A-Za-z0-9._-]+")) return key;
        try {
            MessageDigest sha = MessageDigest.getInstance("SHA-256");
            byte[] digest = sha.digest(((key == null ? "" : key) + "|" + url).getBytes(StandardCharsets.UTF_8));
            StringBuilder out = new StringBuilder("h-");
            for (int i = 0; i < 12; i++) out.append(String.format("%02x", digest[i]));
            return out.toString();
        } catch (Exception e) {
            return "h-" + Integer.toHexString(((key == null ? "" : key) + url).hashCode());
        }
    }

    private static byte[] readFile(File file) {
        try (InputStream in = new FileInputStream(file)) {
            ByteArrayOutputStream out = new ByteArrayOutputStream((int) Math.min(file.length(), MAX_TEXT_BYTES));
            byte[] buffer = new byte[16 * 1024];
            int read;
            while ((read = in.read(buffer)) != -1) out.write(buffer, 0, read);
            return out.toByteArray();
        } catch (Exception e) {
            return null;
        }
    }

    private static void writeAtomically(File file, byte[] bytes) {
        // A temp name of its own: two writers sharing one ".tmp" interleave (the second's truncate
        // lands before the first's write), leaving one body with the other's tail — a cached
        // Open-Meteo answer ending in "}}}" that no longer parses, so the weather stayed blank.
        File temp = uniqueTemp(file, ".tmp");
        try (OutputStream out = new FileOutputStream(temp)) {
            out.write(bytes);
        } catch (Exception e) {
            temp.delete();
            return;
        }
        if (!temp.renameTo(file)) temp.delete();
    }

    private static File uniqueTemp(File file, String suffix) {
        return new File(file.getPath() + "." + Thread.currentThread().getId() + "-" + System.nanoTime() + suffix);
    }

    /**
     * Oldest-first eviction to a file count and byte budget. A writer's temp file is never counted
     * or evicted while it can still be renamed; a crashed writer's is dropped after an hour.
     */
    private static synchronized void prune(File dir, int maxFiles, long maxBytes) {
        File[] files = dir.listFiles();
        if (files == null) return;
        long now = System.currentTimeMillis(), total = 0;
        int count = 0;
        for (File f : files) {
            if (!f.isFile()) continue;
            if (!isTemp(f)) {
                total += f.length();
                count++;
            } else if (now - f.lastModified() > 3_600_000L) f.delete();
        }
        if (count <= maxFiles && total <= maxBytes) return;
        Arrays.sort(files, Comparator.comparingLong(File::lastModified));
        for (File f : files) {
            if (!f.isFile() || isTemp(f)) continue;
            if (count <= maxFiles && total <= maxBytes) break;
            total -= f.length();
            count--;
            f.delete();
        }
    }

    private static boolean isTemp(File f) {
        String name = f.getName();
        return name.endsWith(".part") || name.endsWith(".tmp");
    }
}
