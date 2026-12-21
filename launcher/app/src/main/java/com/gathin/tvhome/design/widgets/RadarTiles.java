package com.gathin.tvhome.design.widgets;

import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.Typeface;

import com.gathin.tvhome.design.DesignContext;

/**
 * Compact card imagery: a fixed 3×2 Web Mercator mosaic of cached OpenStreetMap raster tiles
 * under the newest LibreWXR reflectivity frame. Bitmaps come from the bounded DesignNet image
 * cache, so repeated Home draws never hit the network.
 */
final class RadarTiles {
    private static final int ZOOM = LibreWxr.CARD_ZOOM, COLS = 3, ROWS = 2;
    private static final String OSM_TILE = "https://tile.openstreetmap.org/";

    final LibreWxr.TileGrid grid;
    final Bitmap[] osm;
    final Bitmap[] radar;
    final long frameTime;
    final boolean stale;
    final boolean nowcast;
    final String place;

    private RadarTiles(LibreWxr.TileGrid grid, Bitmap[] osm, Bitmap[] radar, long frameTime,
                       boolean stale, boolean nowcast, String place) {
        this.grid = grid;
        this.osm = osm;
        this.radar = radar;
        this.frameTime = frameTime;
        this.stale = stale;
        this.nowcast = nowcast;
        this.place = place;
    }

    static RadarTiles load(DesignContext ctx, DesignContext.Place place, LibreWxr.Config config, long now) {
        if (place == null || !Double.isFinite(place.latitude) || !Double.isFinite(place.longitude)
                || Math.abs(place.latitude) > 90 || Math.abs(place.longitude) > 180) return null;
        LibreWxr.Metadata meta = LibreWxr.parseMetadata(
                ctx.fetch(LibreWxr.METADATA_URL, LibreWxr.CARD_INTERVAL, "lwxr-card-meta"));
        if (meta == null) return null;
        LibreWxr.Frame frame = meta.latestObserved();
        if (frame == null) frame = meta.frame(meta.frames.size() - 1);
        LibreWxr.TileGrid grid = LibreWxr.TileGrid.around(place.latitude, place.longitude, ZOOM, COLS, ROWS);
        Bitmap[] osm = new Bitmap[grid.tiles];
        Bitmap[] radar = new Bitmap[grid.tiles];
        String shade = config.cells() ? LibreWxr.cellShade("dark") : null;
        int loadedRadar = 0;
        for (int i = 0; i < grid.tiles; i++) {
            int x = grid.x(i), y = grid.y(i);
            osm[i] = ctx.fetchBitmap(OSM_TILE + ZOOM + "/" + x + "/" + y + ".png", 256,
                    "osm:" + ZOOM + "/" + x + "/" + y);
            String url = LibreWxr.tileUrl(frame, ZOOM, x, y, shade, config.lightning());
            radar[i] = ctx.fetchBitmap(url, 256,
                    "lwxr:" + frame.timeSec + ":" + ZOOM + "/" + x + "/" + y + ":" + config.lightning());
            if (radar[i] != null) loadedRadar++;
        }
        if (loadedRadar == 0) return null;
        return new RadarTiles(grid, osm, radar, frame.timeMs(), LibreWxr.stale(meta, now),
                frame.nowcast, place.name == null ? "" : place.name);
    }

    void draw(Canvas c, float w, float h, DesignContext ctx, float u,
              int ink, int muted, int accent, boolean fullBleed, boolean showHeader,
              boolean showLegend) {
        if (w <= 0 || h <= 0) return;
        boolean staleNow = stale || System.currentTimeMillis() - frameTime > LibreWxr.STALE_MS;
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
        p.setColor(0xFF071019);
        c.drawRect(0, 0, w, h, p);
        // Night cartography: invert the bright OSM sheet into dark roads/labels,
        // then keep the radar colours unfiltered on top.
        Paint osmPaint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
        osmPaint.setColorFilter(new android.graphics.ColorMatrixColorFilter(new android.graphics.ColorMatrix(new float[]{
                -0.62f, -0.20f, -0.10f, 0, 196,
                -0.18f, -0.62f, -0.10f, 0, 210,
                -0.12f, -0.18f, -0.58f, 0, 230,
                0, 0, 0, 1, 0})));

        // Cover the card with the fixed camera; only the outer ring is cropped.
        float scale = Math.max(w / (float) grid.widthPx, h / (float) grid.heightPx);
        float originX = w / 2f - (float) grid.placePxX * scale;
        float originY = h / 2f - (float) grid.placePxY * scale;
        int save = c.save();
        c.clipRect(0, 0, w, h);
        for (int i = 0; i < grid.tiles; i++) {
            if (osm[i] == null) continue;
            int col = i % grid.cols, row = i / grid.cols;
            float left = originX + col * 256f * scale;
            float top = originY + row * 256f * scale;
            c.drawBitmap(osm[i], null, new RectF(left, top, left + 256f * scale, top + 256f * scale), osmPaint);
        }

        // Soft veil so the dark sheet stays quiet under the radar.
        p.setColor(0x33071119);
        c.drawRect(0, 0, w, h, p);

        p.setAlpha(0xEE);
        for (int i = 0; i < grid.tiles; i++) {
            if (radar[i] == null) continue;
            int col = i % grid.cols, row = i / grid.cols;
            float left = originX + col * 256f * scale;
            float top = originY + row * 256f * scale;
            c.drawBitmap(radar[i], null, new RectF(left, top, left + 256f * scale, top + 256f * scale), p);
        }
        p.setAlpha(255);

        float cx = originX + (float) grid.placePxX * scale;
        float cy = originY + (float) grid.placePxY * scale;
        p.setStyle(Paint.Style.STROKE);
        p.setStrokeWidth(Math.max(1f, 1.3f * u));
        p.setColor(accent);
        c.drawCircle(cx, cy, Math.max(2.5f, 4.5f * u), p);
        p.setStyle(Paint.Style.FILL);
        c.drawCircle(cx, cy, Math.max(1.2f, 1.8f * u), p);
        c.restoreToCount(save);

        float base = Math.max(9f, Math.min(h * 0.13f, 17f * u));
        float scrim = fullBleed ? base * 2.3f : base * 4.2f;
        p.setShader(new LinearGradient(0, h - scrim, 0, h,
                0x00070E16, fullBleed ? 0xB2070E16 : 0xF2070E16, Shader.TileMode.CLAMP));
        c.drawRect(0, h - scrim, w, h, p);
        p.setShader(null);

        float pad = Math.max(6f, 9f * u);
        String when = RadarCanvas.clock(ctx, frameTime);
        if (!fullBleed && showHeader) {
            p.setTypeface(Typeface.create("sans-serif-condensed", Typeface.BOLD));
            p.setTextSize(base * 0.92f);
            p.setColor(ink);
            p.setLetterSpacing(0.06f);
            c.drawText("RADAR", pad, pad + base * 0.8f, p);
            p.setLetterSpacing(0);
            p.setTypeface(Typeface.create("sans-serif-condensed", Typeface.NORMAL));
            p.setTextSize(base * 0.72f);
            p.setTextAlign(Paint.Align.RIGHT);
            p.setColor(staleNow ? 0xFFFBBF24 : muted);
            c.drawText((staleNow ? "STALE · " : "") + when, w - pad, pad + base * 0.8f, p);
            p.setTextAlign(Paint.Align.LEFT);
        } else if (fullBleed) {
            p.setTypeface(Typeface.create("sans-serif-condensed", Typeface.NORMAL));
            p.setTextSize(base * 0.66f);
            p.setTextAlign(Paint.Align.RIGHT);
            p.setColor(staleNow ? 0xFFFBBF24 : muted);
            c.drawText((staleNow ? "STALE · " : "") + when, w - pad, pad + base * 0.72f, p);
            p.setTextAlign(Paint.Align.LEFT);
        }

        if (showLegend) {
        float legendY = fullBleed ? h - base * 1.75f : h - base * 1.9f;
        float segW = Math.max(8f, 12f * u);
        p.setTypeface(Typeface.create("sans-serif-condensed", Typeface.BOLD));
        p.setTextSize(base * 0.58f);
        p.setColor(muted);
        c.drawText("dBZ", pad, legendY + base * 0.5f, p);
        int[] colors = {0xFF7C93A8, 0xFF38BDF8, 0xFF22C55E, 0xFFEAB308, 0xFFF97316, 0xFFEF4444, 0xFFD946EF};
        for (int i = 0; i < colors.length; i++) {
            p.setColor(colors[i]);
            float x = pad + base * 1.5f + i * (segW + 2f);
            c.drawRect(x, legendY, x + segW, legendY + base * 0.42f, p);
        }
        p.setColor(staleNow ? 0xFFFBBF24 : muted);
        p.setTextAlign(Paint.Align.RIGHT);
        c.drawText(staleNow ? "last good frame" : "live", w - pad, legendY + base * 0.5f, p);
        p.setTextAlign(Paint.Align.LEFT);
        }

        p.setTypeface(Typeface.create("sans-serif-condensed", Typeface.NORMAL));
        p.setTextSize(Math.max(6.5f, base * 0.44f));
        p.setColor(muted);
        p.setTextAlign(Paint.Align.RIGHT);
        String credit = "Radar © LibreWXR (CC BY 4.0) · Map © OpenStreetMap contributors · OpenFreeMap";
        c.drawText(fit(p, credit, w - pad * 2), w - pad, h - pad * 0.45f, p);
        p.setTextAlign(Paint.Align.LEFT);
    }

    private static String fit(Paint p, String value, float maxWidth) {
        if (maxWidth <= 0 || p.measureText(value) <= maxWidth) return value;
        float ellipsis = p.measureText("…");
        int end = value.length();
        while (end > 0 && p.measureText(value, 0, end) + ellipsis > maxWidth) end--;
        return value.substring(0, Math.max(1, end)).trim() + "…";
    }
}
