package com.gathin.tvhome.design;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertSame;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import com.gathin.tvhome.core.doc.ThemeDocument;
import com.gathin.tvhome.core.doc.WidgetNode;

import org.junit.Test;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

public class DesignStoreTest {
    private static final String MINIMAL = "{\"schemaVersion\":1,\"surfaces\":{\"home\":{\"widgets\":[]}}}";

    private static String firstChunkKey(Map<String, String> settings) {
        for (String key : settings.keySet()) {
            if (key.startsWith(DesignStore.SETTING + ".") && !key.equals(DesignStore.MANIFEST_KEY)) {
                return key;
            }
        }
        throw new AssertionError("no chunk keys");
    }

    private static String secondChunkKey(Map<String, String> settings) {
        boolean first = true;
        for (String key : settings.keySet()) {
            if (key.startsWith(DesignStore.SETTING + ".") && !key.equals(DesignStore.MANIFEST_KEY)) {
                if (first) { first = false; continue; }
                return key;
            }
        }
        throw new AssertionError("no second chunk key");
    }

    /** A valid minimal document padded to at least {@code bytes} of UTF-8 JSON. */
    private static String padded(int bytes) {
        String head = "{\"schemaVersion\":1,\"meta\":{\"pad\":\"";
        String tail = "\"},\"surfaces\":{\"home\":{\"widgets\":[]}}}";
        int room = Math.max(0, bytes - head.length() - tail.length());
        return head + "x".repeat(room) + tail;
    }

    @Test
    public void hexRoundTripLoadsTheDocument() {
        String hex = DesignStore.encode(MINIMAL);
        assertEquals(hex.toLowerCase(), hex);
        assertEquals(MINIMAL, DesignStore.json(hex));
        ThemeDocument doc = DesignStore.decode(hex);
        assertNotNull(doc);
        assertEquals(1, doc.schemaVersion());
        // Upper-case hex and surrounding whitespace are tolerated.
        assertNotNull(DesignStore.decode("  " + hex.toUpperCase() + "\n"));
    }

    @Test
    public void absentOrMalformedHexIsNoDesign() {
        assertNull(DesignStore.decode(null));
        assertNull(DesignStore.decode(""));
        assertNull(DesignStore.decode("null"));
        assertNull(DesignStore.decode("7b2"));                     // odd length
        assertNull(DesignStore.decode("7g22"));                    // not hex
        assertNull(DesignStore.json("c328"));                      // invalid UTF-8 sequence
    }

    @Test
    public void chunkedSettingsReassembleAtSixtyFourKilobytesAndOneMegabyte() {
        for (int target : new int[] {64 * 1024, 1024 * 1024}) {
            String document = padded(target);
            Map<String, String> settings = DesignStore.settingsFor(document);
            assertNull("a large document must not write a truncated legacy value", settings.get(DesignStore.SETTING));
            assertNotNull(settings.get(DesignStore.MANIFEST_KEY));
            assertTrue(settings.size() > 2);
            assertEquals(document, DesignStore.json(settings));
            assertEquals(document, DesignStore.json(new HashMap<>(settings)));
        }
    }

    @Test
    public void aSmallDocumentStillWritesTheLegacySingleKey() {
        String document = padded(8 * 1024);
        Map<String, String> settings = DesignStore.settingsFor(document);
        assertEquals(DesignStore.encode(document), settings.get(DesignStore.SETTING));
        assertEquals(document, DesignStore.json(settings));
        // A legacy-only TV still reads.
        Map<String, String> legacy = new HashMap<>();
        legacy.put(DesignStore.SETTING, settings.get(DesignStore.SETTING));
        assertEquals(document, DesignStore.json(legacy));
        assertEquals(document, DesignStore.json(DesignStore.encode(document)));
    }

    @Test
    public void anActiveManifestIsAuthoritativeOverALegacyValue() {
        String document = padded(8 * 1024);
        Map<String, String> settings = DesignStore.settingsFor(document);
        settings.put(DesignStore.SETTING, "00");
        assertEquals(document, DesignStore.json(settings));
    }

    @Test
    public void aPartialManifestIsAnExplicitErrorNotAPrefix() {
        Map<String, String> settings = DesignStore.settingsFor(padded(64 * 1024));
        Map<String, String> missing = new HashMap<>(settings);
        missing.remove(secondChunkKey(missing));
        try {
            DesignStore.json(missing);
            fail("a missing chunk must be rejected");
        } catch (IllegalArgumentException expected) {
            assertTrue(expected.getMessage(), expected.getMessage().contains("incomplete"));
        }
        Map<String, String> noManifest = new HashMap<>(settings);
        noManifest.remove(DesignStore.MANIFEST_KEY);
        assertNull("chunks without a manifest are not live", DesignStore.json(noManifest));
    }

    @Test
    public void aHashMismatchIsAnExplicitError() {
        Map<String, String> settings = DesignStore.settingsFor(padded(64 * 1024));
        String key = firstChunkKey(settings);
        String first = settings.get(key);
        settings.put(key, (first.startsWith("0") ? "1" : "0") + first.substring(1));
        try {
            DesignStore.json(settings);
            fail("a hash mismatch must be rejected");
        } catch (IllegalArgumentException expected) {
            assertTrue(expected.getMessage(), expected.getMessage().contains("SHA-256"));
        }
    }

    @Test
    public void largeDocumentsHaveNoTotalByteCap() {
        String document = padded(1024 * 1024);
        assertEquals(document.getBytes(StandardCharsets.UTF_8).length, document.length());
        assertNotNull(DesignStore.parse(document));
        Map<String, String> settings = DesignStore.settingsFor(document);
        assertEquals(document, DesignStore.json(settings));
        assertNotNull(DesignStore.decode(DesignStore.encode(document)));
    }

    @Test
    public void badJsonWrongVersionOrNoHomeIsNoDesign() {
        assertNull(DesignStore.parse("{"));
        assertNull(DesignStore.parse("[]"));
        assertNull(DesignStore.parse("{\"schemaVersion\":1}"));
        assertNull(DesignStore.parse("{\"schemaVersion\":2,\"surfaces\":{\"home\":{\"widgets\":[]}}}"));
        assertNull(DesignStore.parse("{\"schemaVersion\":1,\"surfaces\":{\"screensaver\":{\"widgets\":[]}}}"));
        assertNull(DesignStore.parse("{\"schemaVersion\":1,\"surfaces\":{\"home\":{\"widgets\":[{\"id\":1}]}}}"));
        assertNull(DesignStore.parse("[".repeat(20_000)));
    }

    @Test
    public void everyBuiltInDesignDecodesFromTheSetting() throws Exception {
        File[] files = new File("../../schema/designs").listFiles((d, n) -> n.endsWith(".json"));
        assertNotNull(files);
        // The built-in gallery grows; this guard only proves the directory was found and has
        // designs to decode. A hard-coded count went stale when the gallery grew from 5 to 9.
        assertTrue("no built-in designs found", files.length > 0);
        for (File file : files) {
            String json = new String(Files.readAllBytes(file.toPath()), StandardCharsets.UTF_8);
            ThemeDocument doc = DesignStore.decode(DesignStore.encode(json));
            assertNotNull(file.getName(), doc);
            assertTrue(file.getName(), doc.surface("screensaver").isPresent());
        }
    }

    @Test
    public void aDesignWithoutAScreensaverGetsItsHomeBackgroundAndAClock() {
        String json = "{\"schemaVersion\":1,\"theme\":{\"fonts\":{"
                + "\"body\":{\"family\":\"Outfit\",\"size\":24},"
                + "\"hero\":{\"family\":\"Fraunces\",\"size\":160}}},"
                + "\"sources\":[{\"id\":\"paper\",\"type\":\"solid\",\"color\":\"#EEE8DCFF\"}],"
                + "\"surfaces\":{\"home\":{\"background\":{\"source\":\"paper\",\"scrim\":0.2},\"widgets\":[]}}}";
        ThemeDocument doc = DesignStore.parse(json);
        assertNotNull(doc);
        ThemeDocument withSaver = DesignStore.withScreensaver(doc);
        assertEquals("paper", withSaver.surface("screensaver").get().background().source());
        List<WidgetNode> widgets = withSaver.widgets("screensaver");
        assertEquals(1, widgets.size());
        assertEquals("clock", widgets.get(0).typeName());
        assertEquals("hero", widgets.get(0).style().get("font").getAsString());
        // A design with its own screensaver is left alone.
        assertSame(withSaver, DesignStore.withScreensaver(withSaver));
    }
}
