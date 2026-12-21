package com.gathin.tvhome.design.widgets;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.time.OffsetDateTime;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;

/**
 * LibreWXR public radar metadata, tiles and overlays. Pure Java so the frame, URL, wording and
 * fallback rules can be checked by JVM tests without a map renderer.
 *
 * <p>Radar tiles and storm cells are LibreWXR (CC BY 4.0). Storm motion is optical flow derived
 * from successive reflectivity frames, never measured radial velocity. Lightning is approximate
 * GOES GLM optical centroids, not ground-strike detections.</p>
 */
final class LibreWxr {
    static final String HOST = "https://api.librewxr.net";
    static final String METADATA_URL = HOST + "/public/weather-maps.json";
    static final String CELLS_URL = HOST + "/v2/storm-cells";
    static final String LIGHTNING_URL = HOST + "/v2/lightning";
    static final String ALERTS_URL = "https://api.weather.gov/alerts/active?point=";
    static final String DARK_STYLE = "https://tiles.openfreemap.org/styles/dark";
    static final String POSITRON_STYLE = "https://tiles.openfreemap.org/styles/positron";
    static final String ATTRIBUTION =
            "Radar © LibreWXR (CC BY 4.0; Italy DPC CC BY-SA 4.0) · Map © OpenStreetMap contributors · OpenFreeMap · OpenMapTiles";
    /** A latest observed frame older than this is labelled STALE, as the IEM path always was. */
    static final long STALE_MS = 20 * 60_000L;
    /** A cached metadata document older than this means the provider refresh is failing. */
    static final long META_STALE_MS = 10 * 60_000L;
    static final long META_INTERVAL = 60_000L;
    static final long OVERLAY_INTERVAL = 5 * 60_000L;
    static final long CARD_INTERVAL = 240_000L;
    static final int CARD_ZOOM = 7;

    private LibreWxr() {}

    static final class Config {
        final Set<String> overlays;
        final String basemap;
        final int timelineSeconds;

        Config(Set<String> overlays, String basemap, int timelineSeconds) {
            this.overlays = Collections.unmodifiableSet(new LinkedHashSet<>(overlays));
            this.basemap = "positron".equals(basemap) ? "positron" : "dark";
            this.timelineSeconds = Math.max(1, Math.min(3, timelineSeconds));
        }

        static Config defaults() {
            return new Config(Set.of("cells", "lightning"), "dark", 1);
        }

        boolean cells() { return overlays.contains("cells"); }
        boolean lightning() { return overlays.contains("lightning"); }
        boolean alerts() { return overlays.contains("alerts"); }
        long frameDelayMs() { return timelineSeconds * 1000L; }
    }

    static final class Frame {
        final long timeSec;
        final String path;
        final boolean nowcast;

        Frame(long timeSec, String path, boolean nowcast) {
            this.timeSec = timeSec;
            this.path = path;
            this.nowcast = nowcast;
        }

        long timeMs() { return timeSec * 1000L; }
    }

    static final class Metadata {
        final String host;
        final long generatedSec;
        final List<Frame> frames;
        final int observedCount;

        Metadata(String host, long generatedSec, List<Frame> frames, int observedCount) {
            this.host = host;
            this.generatedSec = generatedSec;
            this.frames = Collections.unmodifiableList(frames);
            this.observedCount = observedCount;
        }

        Frame frame(int index) {
            return frames.get(Math.max(0, Math.min(frames.size() - 1, index)));
        }

        Frame latestObserved() {
            for (int i = frames.size() - 1; i >= 0; i--) if (!frames.get(i).nowcast) return frames.get(i);
            return null;
        }

        int latestObservedIndex() {
            for (int i = frames.size() - 1; i >= 0; i--) if (!frames.get(i).nowcast) return i;
            return Math.max(0, frames.size() - 1);
        }

        long latestObservedMs() {
            Frame f = latestObserved();
            return f == null ? 0 : f.timeMs();
        }
    }

    static Metadata parseMetadata(String json) {
        if (json == null || json.trim().isEmpty()) return null;
        try {
            JsonObject root = JsonParser.parseString(json).getAsJsonObject();
            JsonObject radar = root.has("radar") && root.get("radar").isJsonObject()
                    ? root.getAsJsonObject("radar") : null;
            if (radar == null) return null;
            String host = root.has("host") && root.get("host").isJsonPrimitive()
                    ? root.get("host").getAsString() : HOST;
            long generated = longValue(root.get("generated"));
            List<Frame> frames = new ArrayList<>();
            int observed = appendFrames(frames, radar.get("past"), false);
            int nowcast = appendFrames(frames, radar.get("nowcast"), true);
            if (frames.isEmpty()) return null;
            frames.sort((a, b) -> Long.compare(a.timeSec, b.timeSec));
            // Keep the declared split as the authoritative observed/nowcast marker.
            return new Metadata(host, generated, frames, observed);
        } catch (RuntimeException ignored) {
            return null;
        }
    }

    private static int appendFrames(List<Frame> out, JsonElement value, boolean nowcast) {
        if (value == null || !value.isJsonArray()) return 0;
        int count = 0;
        for (JsonElement element : (JsonArray) value) {
            if (!element.isJsonObject()) continue;
            JsonObject o = element.getAsJsonObject();
            long time = longValue(o.get("time"));
            if (time <= 0 || !o.has("path") || !o.get("path").isJsonPrimitive()) continue;
            String path = o.get("path").getAsString();
            if (path.isEmpty()) continue;
            out.add(new Frame(time, path, nowcast));
            count++;
        }
        return count;
    }

    private static long longValue(JsonElement value) {
        try {
            return value == null || !value.isJsonPrimitive() ? 0 : value.getAsLong();
        } catch (RuntimeException ignored) {
            return 0;
        }
    }

    /** MapLibre raster tile template for one observed or nowcast frame. */
    static String tileTemplate(Frame frame, String cellShade, boolean lightning) {
        String base = frame.path.startsWith("http") ? frame.path : HOST + frame.path;
        String query = "";
        if (cellShade != null && !cellShade.isEmpty()) query = "cells=" + cellShade;
        if (lightning) query += (query.isEmpty() ? "lightning=dots" : "&lightning=dots");
        return base + "/256/{z}/{x}/{y}/10/1_1.png" + (query.isEmpty() ? "" : "?" + query);
    }

    static String tileUrl(Frame frame, int z, int x, int y, String cellShade, boolean lightning) {
        return tileTemplate(frame, cellShade, lightning)
                .replace("{z}", Integer.toString(z))
                .replace("{x}", Integer.toString(x))
                .replace("{y}", Integer.toString(y));
    }

    /** Dark cartography wants light storm-cell marks; positron wants dark ones. */
    static String cellShade(String basemap) {
        return "positron".equals(basemap) ? "dark" : "light";
    }

    static String styleUrl(String basemap) {
        return "positron".equals(basemap) ? POSITRON_STYLE : DARK_STYLE;
    }

    static String modeLabel(String mode) {
        return "velocity".equals(mode)
                ? "MEASURED RADIAL VELOCITY · IEM NEXRAD"
                : "REFLECTIVITY · LIBREWXR";
    }

    static String cellsLabel() { return "Storm cells · max dBZ"; }
    static String motionLabel() { return "Storm motion (optical flow)"; }
    static String lightningLabel() { return "Approximate optical lightning (≈5 min)"; }
    static String alertsLabel() { return "NWS active alerts"; }
    static String attribution() { return ATTRIBUTION; }

    static boolean stale(Metadata meta, long nowMs) {
        if (meta == null) return true;
        long observed = meta.latestObservedMs();
        if (observed <= 0 || nowMs < observed || nowMs - observed > STALE_MS) return true;
        // Last-good metadata is kept intentionally on network failure, but it must say so.
        return meta.generatedSec > 0 && nowMs - meta.generatedSec * 1000L > META_STALE_MS;
    }

    static String staleNote(Metadata meta, long nowMs) {
        if (meta == null) return "metadata unavailable";
        long observed = meta.latestObservedMs();
        if (observed <= 0 || nowMs < observed || nowMs - observed > STALE_MS) {
            return "last observation " + ageLabel(Math.max(0, nowMs - observed));
        }
        if (meta.generatedSec > 0 && nowMs - meta.generatedSec * 1000L > META_STALE_MS) {
            return "metadata " + ageLabel(nowMs - meta.generatedSec * 1000L);
        }
        return "";
    }

    /** "NOWCAST +10 MIN" for forecast frames, else empty. */
    static String nowcastLabel(Metadata meta, int index) {
        if (meta == null || index < 0 || index >= meta.frames.size()) return "";
        Frame frame = meta.frames.get(index);
        if (!frame.nowcast) return "";
        long base = meta.latestObservedMs();
        long minutes = Math.max(1, Math.round((frame.timeMs() - base) / 60_000.0));
        return "NOWCAST +" + minutes + " MIN";
    }

    static int indexAtOrBefore(Metadata meta, long timeSec) {
        if (meta == null || meta.frames.isEmpty()) return 0;
        int best = 0;
        for (int i = 0; i < meta.frames.size(); i++) {
            if (meta.frames.get(i).timeSec <= timeSec) best = i;
            else break;
        }
        return best;
    }

    static int clampIndex(Metadata meta, int index) {
        if (meta == null || meta.frames.isEmpty()) return 0;
        return Math.max(0, Math.min(meta.frames.size() - 1, index));
    }

    /**
     * The detailed map is used only for reflectivity. Velocity always takes the measured IEM
     * path; a failed or timed-out MapLibre style takes the existing RadarCanvas fallback.
     */
    static boolean useLegacy(boolean velocity, boolean mapFailed, boolean styleTimedOut) {
        return velocity || mapFailed || styleTimedOut;
    }

    static String ageLabel(long ageMs) {
        if (ageMs < 60_000L) return "just now";
        long minutes = Math.max(1, Math.round(ageMs / 60_000.0));
        if (minutes < 60) return minutes + " min ago";
        long hours = Math.max(1, Math.round(minutes / 60.0));
        return hours + " hr ago";
    }

    // ---- storm cells ---------------------------------------------------------------------------

    static final class Cell {
        final double lat, lon, maxDbz, speedKmh, headingDeg, areaKm2;

        Cell(double lat, double lon, double maxDbz, double speedKmh, double headingDeg, double areaKm2) {
            this.lat = lat;
            this.lon = lon;
            this.maxDbz = maxDbz;
            this.speedKmh = speedKmh;
            this.headingDeg = headingDeg;
            this.areaKm2 = areaKm2;
        }
    }

    static List<Cell> parseCells(String json) {
        if (json == null || json.trim().isEmpty()) return Collections.emptyList();
        try {
            JsonArray features = JsonParser.parseString(json).getAsJsonObject().getAsJsonArray("features");
            List<Cell> out = new ArrayList<>();
            for (JsonElement element : features) {
                if (!element.isJsonObject()) continue;
                JsonObject feature = element.getAsJsonObject();
                JsonObject geometry = feature.has("geometry") && feature.get("geometry").isJsonObject()
                        ? feature.getAsJsonObject("geometry") : null;
                if (geometry == null || !geometry.has("coordinates")) continue;
                JsonArray c = geometry.getAsJsonArray("coordinates");
                if (c.size() < 2) continue;
                JsonObject p = feature.has("properties") && feature.get("properties").isJsonObject()
                        ? feature.getAsJsonObject("properties") : new JsonObject();
                double lon = c.get(0).getAsDouble(), lat = c.get(1).getAsDouble();
                if (!finite(lat, lon) || Math.abs(lat) > 90 || Math.abs(lon) > 180) continue;
                out.add(new Cell(lat, lon, number(p, "max_dbz"), number(p, "motion_speed_kmh"),
                        number(p, "motion_heading_deg"), number(p, "area_km2")));
            }
            return out;
        } catch (RuntimeException ignored) {
            return Collections.emptyList();
        }
    }

    /** Points plus 30-minute optical-flow motion lines and arrowheads, clipped to a viewport. */
    static String cellsGeoJson(List<Cell> cells, double west, double south, double east, double north) {
        JsonArray features = new JsonArray();
        boolean hasBounds = finite(west, south, east, north) && west < east && south < north;
        for (Cell cell : cells) {
            if (hasBounds && (cell.lon < west || cell.lon > east || cell.lat < south || cell.lat > north)) continue;
            JsonObject props = new JsonObject();
            props.addProperty("kind", "cell");
            props.addProperty("max_dbz", cell.maxDbz);
            props.addProperty("motion_speed_kmh", cell.speedKmh);
            props.addProperty("motion_heading_deg", cell.headingDeg);
            props.addProperty("area_km2", cell.areaKm2);
            features.add(feature("Point", point(cell.lon, cell.lat), props));

            if (cell.speedKmh < 1 || !finite(cell.headingDeg)) continue;
            // Show half an hour of optical-flow motion, capped so a fast cell stays legible.
            double km = Math.min(120, cell.speedKmh * 0.5);
            if (km < 1) continue;
            double[] end = destination(cell.lat, cell.lon, cell.headingDeg, km);
            JsonObject motion = new JsonObject();
            motion.addProperty("kind", "motion");
            motion.addProperty("max_dbz", cell.maxDbz);
            JsonArray line = new JsonArray();
            line.add(coordinates(cell.lon, cell.lat));
            line.add(coordinates(end[1], end[0]));
            features.add(feature("LineString", line, motion));

            JsonObject arrow = new JsonObject();
            arrow.addProperty("kind", "arrow");
            arrow.addProperty("max_dbz", cell.maxDbz);
            double[] base = destination(end[0], end[1], cell.headingDeg + 180, 6);
            double[] left = destination(base[0], base[1], cell.headingDeg + 90, 3.5);
            double[] right = destination(base[0], base[1], cell.headingDeg - 90, 3.5);
            JsonArray ring = new JsonArray();
            ring.add(coordinates(end[1], end[0]));
            ring.add(coordinates(left[1], left[0]));
            ring.add(coordinates(right[1], right[0]));
            ring.add(coordinates(end[1], end[0]));
            JsonArray polygon = new JsonArray();
            polygon.add(ring);
            features.add(feature("Polygon", polygon, arrow));
        }
        JsonObject collection = new JsonObject();
        collection.addProperty("type", "FeatureCollection");
        collection.add("features", features);
        return collection.toString();
    }

    static String pointGeoJson(double lat, double lon) {
        JsonObject feature = feature("Point", point(lon, lat), new JsonObject());
        JsonObject collection = new JsonObject();
        collection.addProperty("type", "FeatureCollection");
        JsonArray features = new JsonArray();
        features.add(feature);
        collection.add("features", features);
        return collection.toString();
    }

    private static JsonObject feature(String type, JsonElement geometry, JsonObject properties) {
        JsonObject feature = new JsonObject();
        feature.addProperty("type", "Feature");
        feature.add("geometry", geometry);
        feature.add("properties", properties);
        return feature;
    }

    private static JsonObject point(double lon, double lat) {
        JsonObject g = new JsonObject();
        g.addProperty("type", "Point");
        g.add("coordinates", coordinates(lon, lat));
        return g;
    }

    private static JsonArray coordinates(double lon, double lat) {
        JsonArray out = new JsonArray();
        out.add(round(lon));
        out.add(round(lat));
        return out;
    }

    private static double round(double v) { return Math.round(v * 100000.0) / 100000.0; }

    /** Great-circle destination, heading in degrees clockwise from north. */
    static double[] destination(double lat, double lon, double headingDeg, double km) {
        double d = km / 6371.0088;
        double b = Math.toRadians(headingDeg);
        double lat1 = Math.toRadians(lat), lon1 = Math.toRadians(lon);
        double lat2 = Math.asin(Math.sin(lat1) * Math.cos(d) + Math.cos(lat1) * Math.sin(d) * Math.cos(b));
        double lon2 = lon1 + Math.atan2(Math.sin(b) * Math.sin(d) * Math.cos(lat1),
                Math.cos(d) - Math.sin(lat1) * Math.sin(lat2));
        return new double[]{Math.toDegrees(lat2), Math.toDegrees(lon2)};
    }

    private static boolean finite(double... values) {
        for (double v : values) if (!Double.isFinite(v)) return false;
        return true;
    }

    // ---- lightning -----------------------------------------------------------------------------

    static final class Strike {
        final float lat, lon;
        final long timeMs;

        Strike(float lat, float lon, long timeMs) {
            this.lat = lat;
            this.lon = lon;
            this.timeMs = timeMs;
        }
    }

    static final class Lightning {
        final List<Strike> strikes;

        Lightning(List<Strike> strikes) { this.strikes = Collections.unmodifiableList(strikes); }

        static Lightning empty() { return new Lightning(Collections.emptyList()); }
    }

    static Lightning parseLightning(String json) {
        if (json == null || json.trim().isEmpty()) return Lightning.empty();
        try {
            JsonArray features = JsonParser.parseString(json).getAsJsonObject().getAsJsonArray("features");
            List<Strike> out = new ArrayList<>();
            for (JsonElement element : features) {
                if (!element.isJsonObject()) continue;
                JsonObject feature = element.getAsJsonObject();
                JsonObject geometry = feature.has("geometry") && feature.get("geometry").isJsonObject()
                        ? feature.getAsJsonObject("geometry") : null;
                if (geometry == null || !geometry.has("coordinates")) continue;
                JsonArray c = geometry.getAsJsonArray("coordinates");
                if (c.size() < 2) continue;
                double lon = c.get(0).getAsDouble(), lat = c.get(1).getAsDouble();
                if (!finite(lat, lon) || Math.abs(lat) > 90 || Math.abs(lon) > 180) continue;
                long time = 0;
                if (feature.has("properties") && feature.get("properties").isJsonObject()) {
                    JsonObject p = feature.getAsJsonObject("properties");
                    if (p.has("utc") && p.get("utc").isJsonPrimitive()) {
                        try {
                            time = OffsetDateTime.parse(p.get("utc").getAsString()).toInstant().toEpochMilli();
                        } catch (RuntimeException ignored) {
                        }
                    }
                }
                out.add(new Strike((float) lat, (float) lon, time));
            }
            return new Lightning(out);
        } catch (RuntimeException ignored) {
            return Lightning.empty();
        }
    }

    static String lightningGeoJson(Lightning lightning, double west, double south, double east, double north) {
        JsonArray features = new JsonArray();
        boolean hasBounds = finite(west, south, east, north) && west < east && south < north;
        for (Strike strike : lightning.strikes) {
            if (hasBounds && (strike.lon < west || strike.lon > east || strike.lat < south || strike.lat > north)) continue;
            JsonObject props = new JsonObject();
            props.addProperty("kind", "lightning");
            if (strike.timeMs > 0) props.addProperty("utc", strike.timeMs);
            features.add(feature("Point", point(strike.lon, strike.lat), props));
        }
        JsonObject collection = new JsonObject();
        collection.addProperty("type", "FeatureCollection");
        collection.add("features", features);
        return collection.toString();
    }

    // ---- alerts --------------------------------------------------------------------------------

    static final class Alerts {
        final String headline;
        final String geoJson;
        final int count;

        Alerts(String headline, String geoJson, int count) {
            this.headline = headline;
            this.geoJson = geoJson;
            this.count = count;
        }

        static Alerts empty() {
            return new Alerts(null, "{\"type\":\"FeatureCollection\",\"features\":[]}", 0);
        }
    }

    static Alerts parseAlerts(String json) {
        if (json == null || json.trim().isEmpty()) return Alerts.empty();
        try {
            JsonArray features = JsonParser.parseString(json).getAsJsonObject().getAsJsonArray("features");
            JsonArray kept = new JsonArray();
            String headline = null;
            for (JsonElement element : features) {
                if (!element.isJsonObject()) continue;
                JsonObject src = element.getAsJsonObject();
                if (!src.has("geometry") || !src.get("geometry").isJsonObject()) continue;
                JsonObject props = src.has("properties") && src.get("properties").isJsonObject()
                        ? src.getAsJsonObject("properties") : new JsonObject();
                JsonObject feature = new JsonObject();
                feature.addProperty("type", "Feature");
                feature.add("geometry", src.get("geometry"));
                JsonObject clean = new JsonObject();
                clean.addProperty("event", string(props, "event"));
                clean.addProperty("severity", string(props, "severity"));
                feature.add("properties", clean);
                kept.add(feature);
                if (headline == null) {
                    String event = string(props, "event");
                    headline = event.isEmpty() ? string(props, "headline") : event;
                }
            }
            JsonObject collection = new JsonObject();
            collection.addProperty("type", "FeatureCollection");
            collection.add("features", kept);
            return new Alerts(headline != null && !headline.isEmpty() ? headline : null,
                    collection.toString(), kept.size());
        } catch (RuntimeException ignored) {
            return Alerts.empty();
        }
    }

    // ---- compact card tile grid ----------------------------------------------------------------

    /** A small fixed-camera Web Mercator tile mosaic around the TV location. */
    static final class TileGrid {
        final int zoom, cols, rows, minX, minY, tiles;
        final double placePxX, placePxY, widthPx, heightPx;

        TileGrid(int zoom, int cols, int rows, int minX, int minY, double px, double py) {
            this.zoom = zoom;
            this.cols = cols;
            this.rows = rows;
            this.minX = minX;
            this.minY = minY;
            this.tiles = cols * rows;
            this.placePxX = px;
            this.placePxY = py;
            this.widthPx = cols * 256.0;
            this.heightPx = rows * 256.0;
        }

        static TileGrid around(double lat, double lon, int zoom, int cols, int rows) {
            int n = 1 << zoom;
            double world = 256.0 * n;
            double x = ((lon + 180.0) / 360.0) * world;
            double clamped = Math.max(-85.05112878, Math.min(85.05112878, lat));
            double rad = Math.toRadians(clamped);
            double y = (1.0 - Math.log(Math.tan(rad) + 1.0 / Math.cos(rad)) / Math.PI) / 2.0 * world;
            int minX = (int) Math.floor(x / 256.0 - (cols - 1) / 2.0);
            int minY = (int) Math.floor(y / 256.0 - (rows - 1) / 2.0);
            minY = Math.max(0, Math.min(n - rows, minY));
            return new TileGrid(zoom, cols, rows, minX, minY, x - minX * 256.0, y - minY * 256.0);
        }

        int x(int index) {
            int n = 1 << zoom;
            int value = minX + index % cols;
            return ((value % n) + n) % n;
        }

        int y(int index) {
            int n = 1 << zoom;
            return Math.max(0, Math.min(n - 1, minY + index / cols));
        }
    }

    private static double number(JsonObject o, String key) {
        try {
            return o.has(key) && o.get(key).isJsonPrimitive() ? o.get(key).getAsDouble() : 0;
        } catch (RuntimeException ignored) {
            return 0;
        }
    }

    private static String string(JsonObject o, String key) {
        try {
            return o.has(key) && o.get(key).isJsonPrimitive() ? o.get(key).getAsString() : "";
        } catch (RuntimeException ignored) {
            return "";
        }
    }

}
