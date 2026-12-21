package com.gathin.tvhome.design.widgets;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.util.List;

import org.junit.Test;

public class LibreWxrTest {
    private static final String METADATA = "{\"version\":\"2.0\",\"generated\":1080,"
            + "\"host\":\"https://api.librewxr.net\",\"radar\":{"
            + "\"past\":[{\"time\":900,\"path\":\"/v2/radar/900\"},"
            + "{\"time\":960,\"path\":\"/v2/radar/960\"}],"
            + "\"nowcast\":[{\"time\":1020,\"path\":\"/v2/radar/1020\"}]}}";

    @Test public void metadataSeparatesObservedAndNowcastFrames() {
        LibreWxr.Metadata meta = LibreWxr.parseMetadata(METADATA);
        assertNotNull(meta);
        assertEquals(3, meta.frames.size());
        assertEquals(2, meta.observedCount);
        assertEquals(960_000L, meta.latestObservedMs());
        assertEquals(1, meta.latestObservedIndex());
        assertTrue(meta.frame(2).nowcast);
        assertFalse(meta.frame(1).nowcast);
        assertEquals("NOWCAST +1 MIN", LibreWxr.nowcastLabel(meta, 2));
        assertNull(LibreWxr.parseMetadata("{}"));
        assertNull(LibreWxr.parseMetadata("not json"));
    }

    @Test public void staleUsesObservationTimeNotFetchTime() {
        LibreWxr.Metadata meta = LibreWxr.parseMetadata(METADATA);
        long observed = 960_000L;
        assertFalse(LibreWxr.stale(meta, observed + 3 * 60_000L));
        assertTrue(LibreWxr.stale(meta, observed + 21 * 60_000L));
        assertTrue(LibreWxr.stale(meta, observed - 60_000L));
        assertTrue(LibreWxr.stale(null, observed));
    }

    @Test public void reflectivityTileUrlUsesTheVerifiedLibreWxrPath() {
        LibreWxr.Metadata meta = LibreWxr.parseMetadata(METADATA);
        String url = LibreWxr.tileUrl(meta.frame(0), 6, 10, 24, "light", true);
        assertEquals("https://api.librewxr.net/v2/radar/900/256/6/10/24/10/1_1.png"
                + "?cells=light&lightning=dots", url);
        assertFalse(url.startsWith("https://api.libewxr.net"));
        assertEquals("https://api.librewxr.net/v2/radar/900/256/6/10/24/10/1_1.png?cells=dark",
                LibreWxr.tileUrl(meta.frame(0), 6, 10, 24, "dark", false));
        assertEquals("https://api.librewxr.net/v2/radar/900/256/6/10/24/10/1_1.png?lightning=dots",
                LibreWxr.tileUrl(meta.frame(0), 6, 10, 24, null, true));
        assertFalse(url.toLowerCase(java.util.Locale.US).contains("velocity"));
    }

    @Test public void wordingSeparatesOpticalFlowFromMeasuredVelocity() {
        String velocity = LibreWxr.modeLabel("velocity");
        assertTrue(velocity.contains("MEASURED RADIAL VELOCITY"));
        assertTrue(velocity.contains("IEM NEXRAD"));
        assertFalse(velocity.toUpperCase(java.util.Locale.US).contains("DOPPLER"));
        assertTrue(LibreWxr.modeLabel("reflectivity").contains("LIBREWXR"));
        assertTrue(LibreWxr.cellsLabel().contains("max dBZ"));
        assertTrue(LibreWxr.motionLabel().contains("optical flow"));
        assertTrue(LibreWxr.lightningLabel().contains("Approximate optical lightning"));
        assertFalse(LibreWxr.lightningLabel().toLowerCase(java.util.Locale.US).contains("strike"));
        assertTrue(LibreWxr.attribution().contains("LibreWXR"));
        assertTrue(LibreWxr.attribution().contains("OpenStreetMap"));
        assertTrue(LibreWxr.attribution().contains("OpenFreeMap"));
        assertTrue(LibreWxr.styleUrl("dark").endsWith("/dark"));
        assertTrue(LibreWxr.styleUrl("positron").endsWith("/positron"));
    }

    @Test public void fallbackSelectionKeepsMeasuredVelocityAndSurvivesMapFailure() {
        assertTrue(LibreWxr.useLegacy(true, false, false));
        assertTrue(LibreWxr.useLegacy(false, true, false));
        assertTrue(LibreWxr.useLegacy(false, false, true));
        assertFalse(LibreWxr.useLegacy(false, false, false));
    }

    @Test public void cardGridCoversThePlaceAndWrapsTheDateline() {
        LibreWxr.TileGrid grid = LibreWxr.TileGrid.around(40, -100, 7, 3, 2);
        assertEquals(6, grid.tiles);
        assertTrue(grid.placePxX >= 0 && grid.placePxX < grid.widthPx);
        assertTrue(grid.placePxY >= 0 && grid.placePxY < grid.heightPx);
        assertEquals(3, java.util.stream.IntStream.range(0, 3).map(grid::x).distinct().count());
        LibreWxr.TileGrid edge = LibreWxr.TileGrid.around(0, 179.9, 2, 3, 2);
        for (int i = 0; i < edge.tiles; i++) {
            assertTrue(edge.x(i) >= 0 && edge.x(i) < 4);
            assertTrue(edge.y(i) >= 0 && edge.y(i) < 4);
        }
    }

    @Test public void stormCellsCarryOpticalFlowMotionOverlays() {
        String json = "{\"type\":\"FeatureCollection\",\"features\":[{\"type\":\"Feature\","
                + "\"properties\":{\"max_dbz\":45,\"motion_speed_kmh\":60,\"motion_heading_deg\":90,"
                + "\"area_km2\":20},\"geometry\":{\"type\":\"Point\",\"coordinates\":[-100,40]}}]}";
        List<LibreWxr.Cell> cells = LibreWxr.parseCells(json);
        assertEquals(1, cells.size());
        String geo = LibreWxr.cellsGeoJson(cells, -110, 30, -90, 50);
        assertTrue(geo.contains("\"kind\":\"cell\""));
        assertTrue(geo.contains("\"kind\":\"motion\""));
        assertTrue(geo.contains("\"kind\":\"arrow\""));
        assertTrue(LibreWxr.cellsGeoJson(cells, 0, 0, 10, 10).contains("\"features\":[]"));
        double[] east = LibreWxr.destination(0, 0, 90, 111);
        assertEquals(0, east[0], 0.2);
        assertEquals(1, east[1], 0.2);
    }

    @Test public void lightningIsLabelledAndTimeParsed() {
        String json = "{\"features\":[{\"properties\":{\"utc\":\"2026-10-29T12:19:39+00:00\"},"
                + "\"geometry\":{\"type\":\"Point\",\"coordinates\":[-90,40]}}]}";
        LibreWxr.Lightning lightning = LibreWxr.parseLightning(json);
        assertEquals(1, lightning.strikes.size());
        assertTrue(lightning.strikes.get(0).timeMs > 0);
        assertTrue(LibreWxr.lightningGeoJson(lightning, -100, 30, -80, 50).contains("\"kind\":\"lightning\""));
        assertTrue(LibreWxr.lightningGeoJson(lightning, 0, 0, 10, 10).contains("\"features\":[]"));
    }

    @Test public void alertsNeedGeometry() {
        String json = "{\"features\":[{\"properties\":{\"event\":\"Tornado Warning\"},"
                + "\"geometry\":{\"type\":\"Polygon\",\"coordinates\":[[[0,0],[1,0],[1,1],[0,0]]]}},"
                + "{\"properties\":{\"event\":\"No geometry\"},\"geometry\":null}]}";
        LibreWxr.Alerts alerts = LibreWxr.parseAlerts(json);
        assertEquals("Tornado Warning", alerts.headline);
        assertEquals(1, alerts.count);
        assertTrue(alerts.geoJson.contains("Polygon"));
    }
}
