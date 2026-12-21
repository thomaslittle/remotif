package com.gathin.tvhome.design.widgets;

import android.graphics.Canvas;
import android.os.SystemClock;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.Style;

/** Compact current radar card. Detail supplies playback and mode controls. */
final class RadarWidget extends DataWidget {
    private RadarData.Snapshot data;
    private RadarAux aux;
    private GlmEvents.Snapshot lightning;
    private RadarTiles tiles;
    private final String mode;
    private int frame;
    private int tileGeneration;
    private long legacyStartedAt;
    private final GlmGate gate = new GlmGate(System.currentTimeMillis());
    private GlmGate.Event flash;

    RadarWidget(WidgetNode n, Style s, DesignContext c) {
        super(n, s, c);
        mode = "velocity".equals(s.prop("mode", "reflectivity")) ? "velocity" : "reflectivity";
    }

    @Override void onStart() {
        // The compact card rests on the newest scan. Looping history here made a
        // live card sit on a two-hour-old frame; playback lives in the detail view.
        tileGeneration++;
        every(60_000, this::refreshLightning);
        if ("velocity".equals(mode)) every(RadarData.INTERVAL, this::refreshLegacy);
        else every(LibreWxr.CARD_INTERVAL, this::refreshTiles);
    }

    @Override void onStop() {
        tileGeneration++;
    }

    private void refreshTiles() {
        final int gen = ++tileGeneration;
        DesignContext.Place p = ctx.place();
        LibreWxr.Config config = RadarConfig.from(style);
        ctx.io().execute(() -> {
            RadarTiles next = RadarTiles.load(ctx, p, config, System.currentTimeMillis());
            ctx.main().post(() -> {
                if (!started || gen != tileGeneration) return;
                if (next != null) {
                    tiles = next;
                    diagnostics();
                    dataReady();
                    relayout();
                } else if (tiles == null) {
                    // Tiles failed and there is no last good mosaic: use the IEM renderer.
                    refreshLegacy();
                } else {
                    // Keep the last good mosaic; its timestamp turns STALE in draw().
                    relayout();
                }
            });
        });
        // A slow first mosaic must not let the generic 10 s placeholder collapse win.
        later(8_000L, () -> {
            if (tiles == null) refreshLegacy();
        });
    }

    private void refreshLegacy() {
        long now = SystemClock.uptimeMillis();
        if (now - legacyStartedAt < 15_000L) return;
        legacyStartedAt = now;
        DesignContext.Place p = ctx.place();
        work(() -> new Object[]{RadarData.load(ctx, p, mode, System.currentTimeMillis()),
                        "reflectivity".equals(mode) ? RadarAux.load(ctx, p, System.currentTimeMillis()) : null,
                        "reflectivity".equals(mode) ? GlmEvents.load(ctx, p, System.currentTimeMillis()) : null},
                a -> {
                    legacyStartedAt = 0;
                    data = (RadarData.Snapshot) a[0];
                    aux = (RadarAux) a[1];
                    lightning = (GlmEvents.Snapshot) a[2];
                    if (lightning != null) accept(lightning);
                    frame = Math.max(0, data.frames.size() - 1);
                    diagnostics();
                    dataReady();
                });
    }

    private void refreshLightning() {
        if (!"reflectivity".equals(mode) || tiles != null) return;
        DesignContext.Place p = ctx.place();
        work(() -> GlmEvents.load(ctx, p, System.currentTimeMillis()), s -> {
            lightning = s;
            accept(s);
            diagnostics();
            relayout();
        });
    }

    private void accept(GlmEvents.Snapshot s) {
        DesignContext.Place p = ctx.place();
        if (p == null || s == null) return;
        long now = System.currentTimeMillis();
        for (int i = s.flashes.size() - 1; i >= 0; i--) {
            GlmDecoder.Flash f = s.flashes.get(i);
            GlmGate.Event e = gate.accept(f.key(), f.observedAt, now, f.latitude, f.longitude,
                    p.latitude, p.longitude);
            if (e != null) {
                flash = e;
                break;
            }
        }
    }

    private void diagnostics() {
        if (data == null && tiles == null) return;
        com.google.gson.JsonObject status = new com.google.gson.JsonObject();
        status.addProperty("type", "radar");
        status.addProperty("source", tiles != null && !"velocity".equals(mode) ? "librewxr" : "iem");
        status.addProperty("state", tiles != null && !"velocity".equals(mode)
                ? (tiles.stale ? "stale" : "fresh")
                : data == null || data.frames.isEmpty() ? "unavailable"
                : data.stale(System.currentTimeMillis()) ? "stale" : "fresh");
        status.addProperty("station", data == null ? "" : data.station);
        long shown = tiles != null && !"velocity".equals(mode) ? tiles.frameTime
                : data == null || data.frames.isEmpty() ? 0 : data.frames.get(data.frames.size() - 1).time;
        status.addProperty("scanTime", shown);
        status.addProperty("lightningDensityState", aux == null ? "unavailable" : aux.lightningState);
        status.addProperty("lightningDensityTime", aux == null ? 0 : aux.lightningTime);
        status.addProperty("alertsState", aux == null ? "unavailable" : aux.alertState);
        status.addProperty("individualLightning", lightning == null ? "unavailable" : lightning.state);
        status.addProperty("lightningEvents", lightning == null ? 0 : lightning.flashes.size());
        status.addProperty("lightningSatellite", lightning == null ? "" : lightning.satellite);
        long now = System.currentTimeMillis();
        status.addProperty("nearestLightningMiles",
                flash == null || now - flash.observedAt > GlmEvents.MAX_AGE ? 0 : Math.round(flash.miles));
        com.gathin.tvhome.design.WidgetDiagnostics.put(ctx.android(), node.id(), status);
    }

    @Override void draw(Canvas c, float w, float h) {
        android.graphics.Path card = com.gathin.tvhome.design.DetailSpec.cardPath(node, w, h);
        int save = card == null ? 0 : c.save();
        if (card != null) c.clipPath(card);
        if (tiles != null && !"velocity".equals(mode)) {
            tiles.draw(c, w, h, ctx, ctx.scale(), style.color, style.muted, style.accent,
                    style.prop("fullBleed", false), style.prop("showHeader", true),
                    style.prop("showLegend", true));
        } else {
            RadarCanvas.draw(c, w, h, ctx, ctx.place(), data, aux, lightning, flash, frame,
                    false, true, style.color, style.muted, style.accent);
        }
        if (card != null) c.restoreToCount(save);
    }
}
