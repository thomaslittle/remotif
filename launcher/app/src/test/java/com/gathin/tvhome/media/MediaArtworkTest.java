package com.gathin.tvhome.media;

import static org.junit.Assert.*;
import android.graphics.Bitmap;
import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.concurrent.Executor;
import org.junit.Test;

public class MediaArtworkTest {
    static final class Queue implements Executor {
        final ArrayDeque<Runnable> work = new ArrayDeque<>();
        public void execute(Runnable value) { work.add(value); }
        void run() { while (!work.isEmpty()) work.remove().run(); }
    }
    static final class Image implements MediaArtwork.Image {
        final int width, height, bytes;
        Image(int width, int height, int bytes) {
            this.width = width; this.height = height; this.bytes = bytes;
        }
        public Bitmap bitmap() { return null; } // host fake; Android Bitmap is an SDK stub here
        public int width() { return width; }
        public int height() { return height; }
        public int bytes() { return bytes; }
        public int[] sample() {
            int[] values = new int[Math.min(width, 64) * Math.min(height, 64)];
            Arrays.fill(values, 0xff115599); return values;
        }
    }
    static final class Fixture {
        final Queue worker = new Queue(), delivery = new Queue();
        int resolves, decodes;
        Image image = new Image(1280, 1280, 1280 * 1280 * 4);
        final MediaArtwork artwork = new MediaArtwork((session, art) -> {
            resolves++; return MediaArtwork.Source.stream(() -> new ByteArrayInputStream(new byte[]{1}));
        }, worker, delivery, (source, cancellation) -> { decodes++; return image; });
        void finish() { worker.run(); delivery.run(); }
    }

    @Test public void subscribersShareOneLoadAndOnePalette() {
        Fixture f = new Fixture(); List<MediaArtwork.Result> results = new ArrayList<>();
        f.artwork.request("session", "art", 1, results::add);
        f.artwork.request("session", "art", 1, results::add);
        f.finish();
        assertEquals(1, f.resolves); assertEquals(1, f.decodes); assertEquals(2, results.size());
        assertSame(results.get(0).palette, results.get(1).palette);
        assertEquals(6, results.get(0).palette.size());
        assertEquals(1, results.get(0).generation); assertEquals("art", results.get(0).artworkId);
    }
    @Test public void generationMismatchDiscardsOldWorkAndQueuedDelivery() {
        Fixture f = new Fixture(); List<MediaArtwork.Result> results = new ArrayList<>();
        f.artwork.request("s", "old", 1, results::add);
        f.worker.run(); // old result is queued for delivery
        f.artwork.request("s", "new", 2, results::add);
        f.finish();
        assertEquals(1, results.size()); assertEquals("new", results.get(0).artworkId);
        assertEquals(2, results.get(0).generation);
    }
    @Test public void canceledQueuedWorkNeverResolvesSource() {
        Fixture f = new Fixture(); List<MediaArtwork.Result> results = new ArrayList<>();
        f.artwork.request("s", "art", 1, results::add); f.artwork.cancel(); f.finish();
        assertEquals(0, f.resolves); assertTrue(results.isEmpty());
    }
    @Test public void revocationClearsCacheAndPendingDeliveries() {
        Fixture f = new Fixture(); List<MediaArtwork.Result> results = new ArrayList<>();
        f.artwork.request("s", "art", 1, results::add); f.worker.run();
        f.artwork.clear(); f.delivery.run(); assertTrue(results.isEmpty());
        f.artwork.request("s", "art", 2, results::add); f.finish();
        assertEquals(2, f.decodes); assertEquals(1, results.size());
    }
    @Test public void currentAndPreviousAreCachedButNoHistory() {
        Fixture f = new Fixture();
        for (int i = 1; i <= 3; i++) { f.artwork.request("s", "a" + i, i, r -> {}); f.finish(); }
        assertEquals(3, f.decodes);
        f.artwork.request("s", "a2", 4, r -> {}); f.finish(); assertEquals(3, f.decodes);
        f.artwork.request("s", "a1", 5, r -> {}); f.finish(); assertEquals(4, f.decodes);
    }
    @Test public void cacheNeverRetainsMoreThanSixteenMiB() {
        Fixture f = new Fixture(); f.image = new Image(1280, 1280, 9 * 1024 * 1024);
        f.artwork.request("s", "a", 1, r -> {}); f.finish();
        f.artwork.request("s", "b", 2, r -> {}); f.finish();
        f.artwork.request("s", "a", 3, r -> {}); f.finish();
        assertEquals(3, f.decodes);
    }
    @Test public void oversizeOrInvalidDecodedImageIsNotPublishedOrCached() {
        for (Image image : Arrays.asList(new Image(1281, 1, 5124), new Image(0, 2, 4),
                new Image(1280, 1280, MediaArtwork.MAX_CACHE_BYTES + 1))) {
            Fixture f = new Fixture(); f.image = image; List<MediaArtwork.Result> results = new ArrayList<>();
            f.artwork.request("s", "a", 1, results::add); f.finish();
            assertEquals(1, results.size()); assertNull(results.get(0).bitmap);
            assertTrue(results.get(0).palette.isEmpty());
            f.artwork.request("s", "a", 2, r -> {}); f.finish(); assertEquals(2, f.decodes);
        }
    }
    @Test public void sameArtworkIdInDifferentSessionCannotReuseAnotherSource() {
        Fixture f = new Fixture();
        f.artwork.request("one", "a", 1, r -> {}); f.finish();
        f.artwork.request("two", "a", 2, r -> {}); f.finish(); assertEquals(2, f.resolves);
    }
    @Test public void missingSourceIsNormalAndConsumerFailureIsIsolated() {
        Queue worker = new Queue(), delivery = new Queue();
        MediaArtwork artwork = new MediaArtwork((s, a) -> null, worker, delivery,
                (source, cancellation) -> { throw new AssertionError("must not decode missing source"); });
        List<MediaArtwork.Result> results = new ArrayList<>();
        artwork.request("s", "a", 1, r -> { throw new IllegalStateException(); });
        artwork.request("s", "a", 1, results::add); worker.run(); delivery.run();
        assertEquals(1, results.size()); assertTrue(results.get(0).palette.isEmpty());
    }
    @Test public void uriReadIsBoundedAndCancellationClosesStream() throws Exception {
        MediaArtwork.Cancellation cancellation = new MediaArtwork.Cancellation();
        assertEquals(MediaArtwork.MAX_INPUT_BYTES, MediaArtwork.readBounded(
                new ByteArrayInputStream(new byte[MediaArtwork.MAX_INPUT_BYTES]), cancellation).length);
        try {
            MediaArtwork.readBounded(new ByteArrayInputStream(new byte[MediaArtwork.MAX_INPUT_BYTES + 1]), cancellation);
            fail("accepted oversized stream");
        } catch (IOException expected) { }
        boolean[] closed = {false};
        InputStream stream = new ByteArrayInputStream(new byte[]{1}) {
            @Override public void close() throws IOException { closed[0] = true; super.close(); }
        };
        cancellation.attach(stream); cancellation.cancel(); assertTrue(closed[0]);
        try { MediaArtwork.readBounded(stream, cancellation); fail("read canceled source"); }
        catch (IOException expected) { }
    }
    @Test public void dimensionValidationAndSamplingAreBounded() throws Exception {
        assertEquals(4, MediaArtwork.sampleSize(4000, 2000));
        assertEquals(1, MediaArtwork.sampleSize(1280, 1));
        for (int[] size : new int[][]{{0, 1}, {-1, 10}, {Integer.MAX_VALUE, 1}, {32768, 32768}}) {
            try { MediaArtwork.sampleSize(size[0], size[1]); fail("accepted invalid dimensions"); }
            catch (IOException expected) { }
        }
    }
    @Test public void clearDuringDecodeCannotRepopulateSharedState() {
        Queue worker = new Queue(), delivery = new Queue();
        MediaArtwork[] holder = new MediaArtwork[1]; List<MediaArtwork.Result> results = new ArrayList<>();
        holder[0] = new MediaArtwork((s, a) -> MediaArtwork.Source.stream(() -> null), worker, delivery,
                (source, cancel) -> { holder[0].clear(); return new Image(2, 2, 16); });
        holder[0].request("s", "a", 1, results::add); worker.run(); delivery.run();
        assertTrue(results.isEmpty());
    }

    @Test public void publicHttpsSourceUsesSharedCredentialSchemeAndHostRejection() throws Exception {
        for (String url : new String[]{"https://user:secret@1.1.1.1/a", "https://127.0.0.1/a",
                "https://10.0.0.1/a", "https://[::1]/a", "http://1.1.1.1/a", "file:///private/art"}) {
            try (InputStream stream = MediaArtwork.Source.publicHttps(url).openStream()) {
                assertNotNull(stream);
                fail("Shared validator accepted forbidden source");
            } catch (IOException expected) {
                assertEquals("Image unavailable", expected.getMessage());
            }
        }
    }
    @Test public void streamOpenFailurePublishesMissingArtAndIsolatesSubscribers() {
        Queue worker = new Queue(), delivery = new Queue();
        MediaArtwork artwork = new MediaArtwork((s, a) -> MediaArtwork.Source.stream(() -> {
            throw new IOException("Synthetic fetch failure");
        }), worker, delivery);
        List<MediaArtwork.Result> results = new ArrayList<>();
        artwork.request("s", "a", 1, r -> { throw new IllegalStateException(); });
        artwork.request("s", "a", 1, results::add); worker.run(); delivery.run();
        assertEquals(1, results.size()); assertNull(results.get(0).bitmap); assertTrue(results.get(0).palette.isEmpty());
    }
    @Test public void streamOpenedAfterCancellationIsClosedAndNeverPublished() {
        Queue worker = new Queue(), delivery = new Queue();
        MediaArtwork[] holder = new MediaArtwork[1]; boolean[] closed = {false};
        holder[0] = new MediaArtwork((s, a) -> MediaArtwork.Source.stream(() -> {
            holder[0].clear();
            return new ByteArrayInputStream(new byte[]{1}) {
                @Override public void close() throws IOException { closed[0] = true; super.close(); }
            };
        }), worker, delivery);
        List<MediaArtwork.Result> results = new ArrayList<>();
        holder[0].request("s", "a", 1, results::add); worker.run(); delivery.run();
        assertTrue(closed[0]); assertTrue(results.isEmpty());
    }
}
