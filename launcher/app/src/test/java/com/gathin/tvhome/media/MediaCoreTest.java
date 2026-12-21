package com.gathin.tvhome.media;

import static org.junit.Assert.*;

import org.junit.Test;

import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.Random;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;

public class MediaCoreTest {
    private static MediaSnapshot media(String id, MediaSnapshot.State state, long time) {
        return new MediaSnapshot(99, id, "app." + id, "title", "artist", "art-" + id,
                state, MediaSnapshot.Access.AVAILABLE, time);
    }

    @Test public void snapshotIsImmutableAndNormalizesMissingStrings() {
        assertTrue(Modifier.isFinal(MediaSnapshot.class.getModifiers()));
        for (Field field : MediaSnapshot.class.getDeclaredFields()) {
            if (!Modifier.isStatic(field.getModifiers())) {
                assertTrue(field.getName(), Modifier.isFinal(field.getModifiers()));
            }
        }
        MediaSnapshot value = new MediaSnapshot(0, null, null, null, null, null,
                MediaSnapshot.State.PLAYING, MediaSnapshot.Access.AVAILABLE, 12);
        assertEquals("", value.sessionId);
        assertEquals("", value.packageName);
        assertEquals("", value.title);
        assertEquals("", value.artist);
        assertEquals("", value.artworkId);
        assertEquals(12, value.observedAtMs);
    }

    @Test public void stoppedAndInaccessibleSnapshotsCannotRetainMetadata() {
        for (MediaSnapshot.Access access : MediaSnapshot.Access.values()) {
            MediaSnapshot value = new MediaSnapshot(3, "session", "package", "title", "artist", "art",
                    MediaSnapshot.State.STOPPED, access, 25);
            assertCleared(value);
            assertEquals(access, value.access);
        }
        for (MediaSnapshot.Access access : Arrays.asList(MediaSnapshot.Access.DISABLED,
                MediaSnapshot.Access.UNAVAILABLE, MediaSnapshot.Access.REVOKED)) {
            MediaSnapshot value = new MediaSnapshot(3, "session", "package", "title", "artist", "art",
                    MediaSnapshot.State.PLAYING, access, 25);
            assertCleared(value);
            assertEquals(MediaSnapshot.State.STOPPED, value.state);
            assertEquals(access, value.access);
        }
    }

    @Test public void playingWinsOverNewerOrPreviouslySelectedPausedSession() {
        MediaSnapshot playing = media("playing", MediaSnapshot.State.PLAYING, 1);
        MediaSnapshot paused = media("paused", MediaSnapshot.State.PAUSED, 100);
        assertSame(playing, MediaSelection.choose(Arrays.asList(paused, playing), "paused"));
    }

    @Test public void previousSessionWinsOnlyWithinEqualPriority() {
        MediaSnapshot older = media("older", MediaSnapshot.State.PLAYING, 1);
        MediaSnapshot newer = media("newer", MediaSnapshot.State.PLAYING, 100);
        assertSame(older, MediaSelection.choose(Arrays.asList(newer, older), "older"));
        MediaSnapshot paused = media("paused", MediaSnapshot.State.PAUSED, 1);
        assertSame(paused, MediaSelection.choose(Collections.singletonList(paused), "paused"));
    }

    @Test public void tiesUseNewestThenStableSessionIdRegardlessOfInputOrder() {
        MediaSnapshot a = media("a", MediaSnapshot.State.PLAYING, 20);
        MediaSnapshot b = media("b", MediaSnapshot.State.PLAYING, 20);
        MediaSnapshot old = media("old", MediaSnapshot.State.PLAYING, 1);
        for (List<MediaSnapshot> list : Arrays.asList(Arrays.asList(b, old, a), Arrays.asList(a, b, old))) {
            assertSame(a, MediaSelection.choose(list, "absent"));
        }
        assertSame(b, MediaSelection.choose(Arrays.asList(old, b), "absent"));
    }

    @Test public void emptyOrIneligibleCandidatesReturnEmptyStoppedState() {
        assertCleared(MediaSelection.choose(Collections.emptyList(), "old"));
        MediaSnapshot denied = new MediaSnapshot(1, "x", "app", "t", "a", "art",
                MediaSnapshot.State.PLAYING, MediaSnapshot.Access.REVOKED, 10);
        MediaSnapshot noId = media("", MediaSnapshot.State.PLAYING, 10);
        assertCleared(MediaSelection.choose(Arrays.asList(null, denied, noId,
                media("stopped", MediaSnapshot.State.STOPPED, 100)), "old"));
    }

    @Test public void missingArtworkIsStillAnAvailablePlayingSession() {
        MediaSnapshot value = new MediaSnapshot(0, "s", "app", "title", "artist", "",
                MediaSnapshot.State.PLAYING, MediaSnapshot.Access.AVAILABLE, 10);
        assertSame(value, MediaSelection.choose(Collections.singletonList(value), ""));
    }

    @Test public void storeImmediatelyEmitsAndIgnoresObservationTimeAndIncomingRevision() {
        MediaStore store = new MediaStore();
        List<MediaSnapshot> seen = new ArrayList<>();
        store.subscribe(seen::add);
        assertEquals(1, seen.size());
        assertEquals(0, store.snapshot().revision);
        assertEquals(MediaSnapshot.Access.DISABLED, store.snapshot().access);
        MediaSnapshot first = media("s", MediaSnapshot.State.PLAYING, 10);
        assertTrue(store.update(first));
        MediaSnapshot published = store.snapshot();
        assertEquals(1, published.revision);
        assertEquals(10, published.observedAtMs);
        assertEquals(99, first.revision);
        assertFalse(store.update(media("s", MediaSnapshot.State.PLAYING, 20)));
        assertEquals(2, seen.size());
        assertSame(published, store.snapshot());
        assertTrue(store.update(media("s", MediaSnapshot.State.PAUSED, 30)));
        assertEquals(2, store.snapshot().revision);
        assertEquals(3, seen.size());
    }

    @Test public void everyMetadataAndAccessChangeIsSemantic() {
        MediaStore store = new MediaStore();
        MediaSnapshot.State playing = MediaSnapshot.State.PLAYING;
        MediaSnapshot.Access available = MediaSnapshot.Access.AVAILABLE;
        assertTrue(store.update(new MediaSnapshot(0, "s", "p", "t", "a", "i", playing, available, 1)));
        assertTrue(store.update(new MediaSnapshot(0, "s2", "p", "t", "a", "i", playing, available, 1)));
        assertTrue(store.update(new MediaSnapshot(0, "s2", "p2", "t", "a", "i", playing, available, 1)));
        assertTrue(store.update(new MediaSnapshot(0, "s2", "p2", "t2", "a", "i", playing, available, 1)));
        assertTrue(store.update(new MediaSnapshot(0, "s2", "p2", "t2", "a2", "i", playing, available, 1)));
        assertTrue(store.update(new MediaSnapshot(0, "s2", "p2", "t2", "a2", "i2", playing, available, 1)));
        assertTrue(store.update(new MediaSnapshot(0, "s2", "p2", "t2", "a2", "i2", playing,
                MediaSnapshot.Access.REVOKED, 2)));
        assertEquals(7, store.snapshot().revision);
        assertCleared(store.snapshot());
        assertEquals(MediaSnapshot.Access.REVOKED, store.snapshot().access);
    }

    @Test public void unsubscribeIsIdempotentAndSubscriptionsAreIndependent() {
        MediaStore store = new MediaStore();
        AtomicInteger calls = new AtomicInteger();
        java.util.function.Consumer<MediaSnapshot> listener = value -> calls.incrementAndGet();
        Runnable first = store.subscribe(listener);
        Runnable second = store.subscribe(listener);
        assertEquals(2, calls.get());
        first.run();
        first.run();
        store.update(media("s", MediaSnapshot.State.PLAYING, 1));
        assertEquals(3, calls.get());
        second.run();
        store.update(media("s", MediaSnapshot.State.PAUSED, 2));
        assertEquals(3, calls.get());
    }

    @Test public void reentrantUpdateIsDeliveredInRevisionOrderToAllListeners() {
        MediaStore store = new MediaStore();
        store.subscribe(value -> {
            if (value.revision == 1) store.update(media("s", MediaSnapshot.State.PAUSED, 2));
        });
        List<Long> seen = new ArrayList<>();
        store.subscribe(value -> seen.add(value.revision));
        store.update(media("s", MediaSnapshot.State.PLAYING, 1));
        assertEquals(Arrays.asList(0L, 1L, 2L), seen);
    }

    @Test public void failingListenerCannotBlockOtherListenersOrFutureUpdates() {
        MediaStore store = new MediaStore();
        Runnable unsubscribe = store.subscribe(value -> { throw new IllegalStateException("listener failure"); });
        List<Long> seen = new ArrayList<>();
        store.subscribe(value -> seen.add(value.revision));
        store.update(media("s", MediaSnapshot.State.PLAYING, 1));
        unsubscribe.run();
        store.update(media("s", MediaSnapshot.State.PAUSED, 2));
        assertEquals(Arrays.asList(0L, 1L, 2L), seen);
    }

    @Test public void concurrentUpdateDoesNotRunCallbacksUnderStoreLock() throws Exception {
        MediaStore store = new MediaStore();
        CountDownLatch entered = new CountDownLatch(1);
        CountDownLatch release = new CountDownLatch(1);
        store.subscribe(value -> {
            if (value.revision == 1) {
                entered.countDown();
                try { assertTrue(release.await(5, TimeUnit.SECONDS)); }
                catch (InterruptedException e) { throw new AssertionError(e); }
            }
        });
        List<Long> seen = Collections.synchronizedList(new ArrayList<>());
        store.subscribe(value -> seen.add(value.revision));
        Thread first = new Thread(() -> store.update(media("s", MediaSnapshot.State.PLAYING, 1)));
        first.start();
        try {
            assertTrue(entered.await(5, TimeUnit.SECONDS));
            Thread second = new Thread(() -> store.update(media("s", MediaSnapshot.State.PAUSED, 2)));
            second.start();
            second.join(1000);
            assertFalse("update blocked by callback", second.isAlive());
            assertEquals(2, store.snapshot().revision);
        } finally { release.countDown(); first.join(5000); }
        assertFalse(first.isAlive());
        assertEquals(Arrays.asList(0L, 1L, 2L), seen);
    }

    @Test public void monochromeAndBrightSamplesHaveOpaqueReadableRoles() {
        for (int color : new int[] {0xff000000, 0xffffffff, 0xff777777, 0xffaaaaaa,
                0xffffff00, 0xff00ffff, 0xffff00ff, 0xff0000ff}) {
            int[] pixels = new int[64 * 64];
            Arrays.fill(pixels, color);
            int[] original = pixels.clone();
            Map<String, Integer> palette = MediaPalette.extract(pixels, 64, 64);
            assertRoles(palette);
            assertArrayEquals(original, pixels);
            assertEquals(palette, MediaPalette.extract(pixels, 64, 64));
        }
    }

    @Test public void paletteKeepsDominantHueAndCanFindMinorityVibrantAccent() {
        int[] pixels = new int[100];
        Arrays.fill(pixels, 0xff202020);
        Arrays.fill(pixels, 90, 100, 0xffff3030);
        Map<String, Integer> palette = MediaPalette.extract(pixels, 10, 10);
        assertEquals(Integer.valueOf(0xff202020), palette.get("background"));
        int accent = palette.get("accent");
        assertTrue(((accent >> 16) & 255) > ((accent >> 8) & 255));
        assertRoles(palette);
    }

    @Test public void paletteOrderDoesNotDependOnPixelOrderAndAlwaysMeetsContrast() {
        Random random = new Random(38);
        for (int sample = 0; sample < 40; sample++) {
            int[] pixels = new int[64];
            for (int i = 0; i < pixels.length; i++) pixels[i] = 0xff000000 | random.nextInt(0x1000000);
            Map<String, Integer> result = MediaPalette.extract(pixels, 8, 8);
            assertRoles(result);
            for (int i = pixels.length - 1; i > 0; i--) {
                int j = random.nextInt(i + 1), value = pixels[i];
                pixels[i] = pixels[j]; pixels[j] = value;
            }
            assertEquals(result, MediaPalette.extract(pixels, 8, 8));
        }
    }

    @Test public void transparentArtDoesNotInventPaletteAndResultIsUnmodifiable() {
        assertTrue(MediaPalette.extract(new int[] {0x00ff0000}, 1, 1).isEmpty());
        Map<String, Integer> palette = MediaPalette.extract(new int[] {0xff112233, 0x00ffffff}, 2, 1);
        assertEquals(Integer.valueOf(0xff112233), palette.get("background"));
        assertThrows(UnsupportedOperationException.class, () -> palette.put("background", 0));
    }

    @Test public void extractionRejectsOversizedAndMalformedSamplesBeforeWork() {
        assertThrows(IllegalArgumentException.class, () -> MediaPalette.extract(new int[65], 65, 1));
        assertThrows(IllegalArgumentException.class, () -> MediaPalette.extract(new int[1], 1, 65));
        assertThrows(IllegalArgumentException.class, () -> MediaPalette.extract(new int[1], 0, 1));
        assertThrows(IllegalArgumentException.class, () -> MediaPalette.extract(new int[1], -1, -1));
        assertThrows(IllegalArgumentException.class, () -> MediaPalette.extract(new int[1], 2, 2));
        assertThrows(IllegalArgumentException.class, () -> MediaPalette.extract(null, 1, 1));
    }

    private static void assertCleared(MediaSnapshot value) {
        assertEquals(MediaSnapshot.State.STOPPED, value.state);
        assertEquals("", value.sessionId);
        assertEquals("", value.packageName);
        assertEquals("", value.title);
        assertEquals("", value.artist);
        assertEquals("", value.artworkId);
    }

    private static void assertRoles(Map<String, Integer> palette) {
        assertEquals(new java.util.HashSet<>(Arrays.asList("background", "panel", "text", "muted", "accent", "border")),
                palette.keySet());
        for (int color : palette.values()) assertEquals(255, color >>> 24);
        for (String surface : Arrays.asList("background", "panel")) {
            assertTrue("text on " + surface, contrast(palette.get("text"), palette.get(surface)) >= 4.5);
            assertTrue("muted on " + surface, contrast(palette.get("muted"), palette.get(surface)) >= 4.5);
            assertTrue("accent on " + surface, contrast(palette.get("accent"), palette.get(surface)) >= 3);
            assertTrue("border on " + surface, contrast(palette.get("border"), palette.get(surface)) >= 3);
        }
    }

    private static double contrast(int a, int b) {
        double x = luminance(a), y = luminance(b);
        return (Math.max(x, y) + .05) / (Math.min(x, y) + .05);
    }

    private static double luminance(int rgb) {
        double[] channels = new double[] {(rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255};
        for (int i = 0; i < 3; i++) {
            double c = channels[i] / 255;
            channels[i] = c <= .04045 ? c / 12.92 : Math.pow((c + .055) / 1.055, 2.4);
        }
        return channels[0] * .2126 + channels[1] * .7152 + channels[2] * .0722;
    }
}
