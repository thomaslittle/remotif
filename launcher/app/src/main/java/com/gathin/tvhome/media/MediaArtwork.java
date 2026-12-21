package com.gathin.tvhome.media;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;

import com.gathin.tvhome.design.DesignNet;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.concurrent.Executor;
import java.util.function.Consumer;

/**
 * Runtime-owned, memory-only artwork pipeline. Share one instance across all consumers.
 * Worker MUST be a serial executor running off the UI thread, such as a dedicated
 * single-thread executor. A parallel pool is unsupported: cancellation cannot interrupt a
 * native decode already executing, so serial execution prevents it overlapping the next load.
 * Delivery and request/cancel/clear belong to the same serial lifecycle executor (normally
 * Android main). Never recycle a published Bitmap:
 * a consumer may still own it during a crossfade after eviction or access revocation.
 */
public final class MediaArtwork {
    public static final int MAX_EDGE = 1280;
    public static final int MAX_INPUT_BYTES = 8 * 1024 * 1024;
    public static final int MAX_CACHE_BYTES = 16 * 1024 * 1024;
    private static final long MAX_SOURCE_PIXELS = 100_000_000L;

    /** Trusted TV adapter only; never resolve a client-supplied path or URL. */
    public interface SourceResolver { Source resolve(String sessionId, String artworkId) throws IOException; }
    public interface StreamOpener { InputStream open() throws IOException; }

    /** Session-supplied Bitmap, permitted content, or the shared validated public HTTPS stream. */
    public static final class Source {
        private final Bitmap bitmap;
        private final StreamOpener stream;
        private Source(Bitmap bitmap, StreamOpener stream) { this.bitmap = bitmap; this.stream = stream; }
        public static Source bitmap(Bitmap bitmap) { return new Source(Objects.requireNonNull(bitmap), null); }
        public static Source stream(StreamOpener stream) { return new Source(null, Objects.requireNonNull(stream)); }
        /** Worker-only open: shared URL/redirect checks, no disk/history, explicit media cap. */
        public static Source publicHttps(String url) {
            Objects.requireNonNull(url);
            return stream(() -> DesignNet.openPublicImage(url, MAX_INPUT_BYTES));
        }
        InputStream openStream() throws IOException {
            if (stream == null) throw new IOException("Artwork stream unavailable");
            return stream.open();
        }
    }

    public static final class Result {
        public final long generation;
        public final String artworkId;
        /** Null means missing/invalid artwork, not failed media access. Treat bitmap as read-only. */
        public final Bitmap bitmap;
        public final Map<String, Integer> palette;
        private Result(long generation, String artworkId, Entry entry) {
            this.generation = generation; this.artworkId = artworkId;
            bitmap = entry == null ? null : entry.bitmap;
            palette = entry == null ? Collections.emptyMap() : entry.palette;
        }
    }

    // Codec boundary permits host tests without executing Android SDK stubs.
    interface Image {
        Bitmap bitmap(); int width(); int height(); int bytes(); int[] sample();
    }
    interface Decoder { Image decode(Source source, Cancellation cancellation) throws IOException; }

    private final Object lock = new Object();
    private final SourceResolver resolver;
    private final Executor worker, delivery;
    private final Decoder decoder;
    private final LinkedHashMap<Key, Entry> cache = new LinkedHashMap<>(4, .75f, true);
    private final List<Delivery> pending = new ArrayList<>();
    private int cacheBytes;
    private long epoch;
    private long generation;
    private Key selected;
    private Work active;

    /**
     * worker: serial, off-main executor; delivery: serial lifecycle executor (Android main).
     * The runtime owns both executors and must retain the worker across generation changes;
     * do not replace it to bypass a canceled decode that is still finishing.
     */
    public MediaArtwork(SourceResolver resolver, Executor worker, Executor delivery) {
        this(resolver, worker, delivery, MediaArtwork::decode);
    }

    MediaArtwork(SourceResolver resolver, Executor worker, Executor delivery, Decoder decoder) {
        this.resolver = Objects.requireNonNull(resolver); this.worker = Objects.requireNonNull(worker);
        this.delivery = Objects.requireNonNull(delivery); this.decoder = Objects.requireNonNull(decoder);
    }

    /** Same identity/generation subscribers share work. Any change invalidates old completions. */
    public void request(String sessionId, String artworkId, long generation, Consumer<Result> done) {
        Objects.requireNonNull(done);
        if (sessionId == null || sessionId.isEmpty() || artworkId == null || artworkId.isEmpty())
            throw new IllegalArgumentException("Session and opaque artwork identity required");
        Key key = new Key(sessionId, artworkId);
        Work start = null; Delivery ready = null;
        synchronized (lock) {
            if (!key.equals(selected) || generation != this.generation) {
                cancelLocked(); selected = key; this.generation = generation;
            }
            Entry hit = cache.get(key);
            if (hit != null) {
                ready = new Delivery(epoch, generation, key, hit, Collections.singletonList(done));
                pending.add(ready);
            } else if (active != null) {
                active.callbacks.add(done);
            } else {
                start = new Work(epoch, generation, key); start.callbacks.add(done); active = start;
            }
        }
        if (ready != null) schedule(ready);
        if (start != null) {
            Work work = start;
            try { worker.execute(() -> load(work)); }
            catch (RuntimeException rejected) { complete(work, null); }
        }
    }

    /** Invalidate work and queued callbacks; retain only the bounded current/previous cache. */
    public void cancel() { synchronized (lock) { cancelLocked(); } }

    /** Access loss/stop: release every pipeline-owned bitmap, palette, stream and callback. */
    public void clear() {
        synchronized (lock) { cancelLocked(); cache.clear(); cacheBytes = 0; }
    }

    private void cancelLocked() {
        epoch++; selected = null;
        if (active != null) { active.cancel.cancel(); active.callbacks.clear(); active = null; }
        for (Delivery value : pending) value.release();
        pending.clear();
    }

    private void load(Work work) {
        Entry entry = null;
        try {
            work.cancel.check();
            Source source = resolver.resolve(work.key.session, work.key.art);
            work.cancel.check();
            if (source != null) {
                Image image = decoder.decode(source, work.cancel);
                work.cancel.check();
                if (image != null && image.width() > 0 && image.height() > 0
                        && image.width() <= MAX_EDGE && image.height() <= MAX_EDGE
                        && image.bytes() > 0 && image.bytes() <= MAX_CACHE_BYTES) {
                    Map<String, Integer> palette = MediaPalette.extract(image.sample(),
                            Math.min(image.width(), 64), Math.min(image.height(), 64));
                    entry = new Entry(image.bitmap(), image.bytes(), palette);
                }
            }
        } catch (IOException | RuntimeException | OutOfMemoryError ignored) {
            // Missing, inaccessible or malformed artwork is normal. No source strings in logs.
        } finally { work.cancel.closeStream(); }
        complete(work, entry);
    }

    private void complete(Work work, Entry entry) {
        Delivery ready;
        synchronized (lock) {
            if (active != work || epoch != work.epoch || work.cancel.canceled) return;
            active = null;
            if (entry != null) {
                Entry previous = cache.put(work.key, entry);
                if (previous != null) cacheBytes -= previous.bytes;
                cacheBytes += entry.bytes;
                while (cache.size() > 2 || cacheBytes > MAX_CACHE_BYTES) {
                    Key oldest = cache.keySet().iterator().next();
                    cacheBytes -= cache.remove(oldest).bytes;
                }
            }
            ready = new Delivery(work.epoch, work.generation, work.key, entry, work.callbacks);
            work.callbacks.clear(); pending.add(ready);
        }
        schedule(ready);
    }

    private void schedule(Delivery ready) {
        try { delivery.execute(ready); }
        catch (RuntimeException rejected) {
            synchronized (lock) { pending.remove(ready); ready.release(); }
        }
    }

    private final class Delivery implements Runnable {
        final long epoch, generation;
        final Key key;
        Entry entry;
        final List<Consumer<Result>> callbacks;
        Delivery(long epoch, long generation, Key key, Entry entry, List<Consumer<Result>> callbacks) {
            this.epoch = epoch; this.generation = generation; this.key = key; this.entry = entry;
            this.callbacks = new ArrayList<>(callbacks);
        }
        public void run() {
            List<Consumer<Result>> listeners; Result result;
            synchronized (lock) {
                if (!pending.remove(this) || epoch != MediaArtwork.this.epoch) { release(); return; }
                result = new Result(generation, key.art, entry);
                listeners = new ArrayList<>(callbacks); release();
            }
            for (Consumer<Result> callback : listeners) {
                synchronized (lock) { if (epoch != MediaArtwork.this.epoch) return; }
                try { callback.accept(result); } catch (RuntimeException ignored) { }
            }
        }
        void release() { entry = null; callbacks.clear(); }
    }

    private static final class Work {
        final long epoch, generation; final Key key;
        final Cancellation cancel = new Cancellation();
        final List<Consumer<Result>> callbacks = new ArrayList<>();
        Work(long epoch, long generation, Key key) { this.epoch = epoch; this.generation = generation; this.key = key; }
    }
    private static final class Key {
        final String session, art;
        Key(String session, String art) { this.session = session; this.art = art; }
        @Override public boolean equals(Object other) {
            return other instanceof Key && session.equals(((Key) other).session) && art.equals(((Key) other).art);
        }
        @Override public int hashCode() { return Objects.hash(session, art); }
    }
    private static final class Entry {
        final Bitmap bitmap; final int bytes; final Map<String, Integer> palette;
        Entry(Bitmap bitmap, int bytes, Map<String, Integer> palette) {
            this.bitmap = bitmap; this.bytes = bytes; this.palette = palette;
        }
    }

    static final class Cancellation {
        volatile boolean canceled;
        private InputStream stream;
        void check() throws IOException { if (canceled) throw new IOException("Artwork canceled"); }
        synchronized void attach(InputStream value) throws IOException {
            if (canceled) { if (value != null) value.close(); check(); }
            stream = value;
        }
        synchronized void closeStream() {
            if (stream != null) { try { stream.close(); } catch (IOException ignored) { } stream = null; }
        }
        synchronized void cancel() { canceled = true; closeStream(); }
    }

    static byte[] readBounded(InputStream stream, Cancellation cancellation) throws IOException {
        if (stream == null) throw new IOException("Artwork unavailable");
        cancellation.attach(stream);
        try {
            ByteArrayOutputStream bytes = new ByteArrayOutputStream(16 * 1024);
            byte[] buffer = new byte[16 * 1024]; int count;
            while (true) {
                cancellation.check();
                count = stream.read(buffer, 0, Math.min(buffer.length, MAX_INPUT_BYTES + 1 - bytes.size()));
                if (count == -1) break;
                if (count == 0) throw new IOException("Artwork stream made no progress");
                if (bytes.size() + count > MAX_INPUT_BYTES) throw new IOException("Artwork exceeds input limit");
                bytes.write(buffer, 0, count);
            }
            cancellation.check(); return bytes.toByteArray();
        } finally { cancellation.closeStream(); }
    }

    static int sampleSize(int width, int height) throws IOException {
        if (width < 1 || height < 1 || width > 32768 || height > 32768
                || (long) width * height > MAX_SOURCE_PIXELS) throw new IOException("Invalid artwork dimensions");
        int sample = 1;
        while ((width + sample - 1) / sample > MAX_EDGE || (height + sample - 1) / sample > MAX_EDGE) sample *= 2;
        return sample;
    }

    private static Image decode(Source source, Cancellation cancellation) throws IOException {
        Bitmap bitmap;
        if (source.bitmap != null) {
            Bitmap supplied = source.bitmap;
            if (supplied.isRecycled()) return null;
            sampleSize(supplied.getWidth(), supplied.getHeight());
            float scale = Math.min(1f, (float) MAX_EDGE / Math.max(supplied.getWidth(), supplied.getHeight()));
            Bitmap scaled = Bitmap.createScaledBitmap(supplied, Math.max(1, (int) (supplied.getWidth() * scale)),
                    Math.max(1, (int) (supplied.getHeight() * scale)), true);
            cancellation.check();
            // A software immutable copy is safe for palette reads, including hardware sources.
            bitmap = scaled.copy(Bitmap.Config.ARGB_8888, false);
        } else {
            byte[] bytes = readBounded(source.openStream(), cancellation);
            BitmapFactory.Options options = new BitmapFactory.Options(); options.inJustDecodeBounds = true;
            BitmapFactory.decodeByteArray(bytes, 0, bytes.length, options);
            options.inSampleSize = sampleSize(options.outWidth, options.outHeight);
            options.inJustDecodeBounds = false; options.inScaled = false;
            options.inPreferredConfig = Bitmap.Config.ARGB_8888;
            cancellation.check(); bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.length, options);
        }
        cancellation.check();
        return bitmap == null ? null : new BitmapImage(bitmap);
    }

    private static final class BitmapImage implements Image {
        final Bitmap value;
        BitmapImage(Bitmap value) { this.value = value; }
        public Bitmap bitmap() { return value; }
        public int width() { return value.getWidth(); }
        public int height() { return value.getHeight(); }
        public int bytes() { return value.getAllocationByteCount(); }
        public int[] sample() {
            int w = Math.min(width(), 64), h = Math.min(height(), 64);
            Bitmap sample = Bitmap.createScaledBitmap(value, w, h, true);
            int[] pixels = new int[w * h]; sample.getPixels(pixels, 0, w, 0, 0, w, h); return pixels;
        }
    }
}
