package com.gathin.tvhome.design.widgets;

import android.animation.ValueAnimator;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.PointF;
import android.graphics.drawable.GradientDrawable;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.View;
import android.view.animation.DecelerateInterpolator;
import android.view.Gravity;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DetailLook;
import com.gathin.tvhome.design.Style;

import org.maplibre.android.MapLibre;
import org.maplibre.android.camera.CameraUpdateFactory;
import org.maplibre.android.geometry.LatLng;
import org.maplibre.android.geometry.LatLngBounds;
import org.maplibre.android.maps.MapLibreMap;
import org.maplibre.android.maps.MapLibreMapOptions;
import org.maplibre.android.maps.MapView;
import org.maplibre.android.style.expressions.Expression;
import org.maplibre.android.style.layers.CircleLayer;
import org.maplibre.android.style.layers.FillLayer;
import org.maplibre.android.style.layers.LineLayer;
import org.maplibre.android.style.layers.Property;
import org.maplibre.android.style.layers.PropertyFactory;
import org.maplibre.android.style.layers.RasterLayer;
import org.maplibre.android.style.sources.GeoJsonSource;
import org.maplibre.android.style.sources.RasterSource;
import org.maplibre.android.style.sources.TileSet;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * Radar detail window. Reflectivity is a native MapLibre map with LibreWXR radar frames and
 * optical-flow storm cells; velocity and every map failure keep the original IEM RadarCanvas
 * path, so a missing GL runtime or style never turns the window into a crash or a blank panel.
 *
 * <p>Keys: D-pad pans the map, CHANNEL_UP/DOWN zooms, OK pauses playback, MENU switches between
 * reflectivity and measured velocity, BACK closes through the host.</p>
 */
public final class RadarDetail extends FrameLayout implements com.gathin.tvhome.design.FullBleed {
    private static final String TAG = "RadarDetail";
    private String windowShape = "rect";
    private float windowSlant, windowRadius;
    private static final String HOME_SRC = "lwxr-home";
    private static final String HOME_LAYER = "lwxr-home-layer";
    private static final String ALERT_SRC = "lwxr-alerts";
    private static final String ALERT_FILL = "lwxr-alerts-fill";
    private static final String ALERT_LINE = "lwxr-alerts-line";
    private static final String CELL_SRC = "lwxr-cells";
    private static final String CELL_LAYER = "lwxr-cells-circle";
    private static final String MOTION_LAYER = "lwxr-cells-motion";
    private static final String ARROW_LAYER = "lwxr-cells-arrow";
    private static final String LIGHTNING_SRC = "lwxr-lightning";
    private static final String LIGHTNING_HALO = "lwxr-lightning-halo";
    private static final String LIGHTNING_CORE = "lwxr-lightning-core";
    private static final long STYLE_TIMEOUT_MS = 12_000L;
    private static final long PAN_REPEAT_MS = 90L;

    private final DesignContext ctx;
    private final DetailLook look;
    private final LibreWxr.Config config;
    private final LegacyView legacy;
    private final RadarOverlay overlay;
    private final LinearLayout toolbar;
    private final List<TextView> toolbarButtons = new ArrayList<>();
    private boolean toolbarMode = true;
    private int toolbarIndex;

    private MapView mapView;
    private MapLibreMap map;
    private org.maplibre.android.maps.Style mapStyle;
    private final MapLibreMap.OnCameraIdleListener cameraIdle = this::onCameraIdle;
    private String rasterAnchor = HOME_LAYER;
    private final long[] slotTime = {-1, -1, -1};
    private final RasterSource[] slotSource = new RasterSource[3];
    private final RasterLayer[] slotLayer = new RasterLayer[3];
    private ValueAnimator fade;

    private LibreWxr.Metadata meta;
    private int frameIndex;
    private long lastShownTime;
    private boolean playing = true;
    private boolean velocity;
    private boolean fallback;
    private boolean mapAttempted;
    private boolean mapFailed;
    private boolean styleReady;
    private boolean released;
    private boolean active = true;
    private int generation;
    private String metaError = "";
    private boolean metaLoading;
    private boolean overlaysLoading;
    private String fallbackReason = "";
    private long lastPanAt;

    private RadarData.Snapshot data;
    private RadarAux aux;
    private GlmEvents.Snapshot lightning;
    private final GlmGate gate = new GlmGate(System.currentTimeMillis());
    private GlmGate.Event flash;
    private int legacyIndex;
    private boolean legacyLoading;

    private List<LibreWxr.Cell> cells = new ArrayList<>();
    private LibreWxr.Lightning lightningOverlay = LibreWxr.Lightning.empty();
    private LibreWxr.Alerts alerts = LibreWxr.Alerts.empty();
    private String overlayError = "";

    private final Runnable playback = new Runnable() {
        @Override public void run() {
            if (!active) return;
            if (playing) {
                if (legacyVisible()) advanceLegacy(); else advanceMap();
            }
            schedulePlayback();
        }
    };
    private final Runnable metadataTick = new Runnable() {
        @Override public void run() {
            if (!active) return;
            refreshMetadata();
            ctx.main().postDelayed(this, LibreWxr.META_INTERVAL);
        }
    };
    private final Runnable legacyTick = new Runnable() {
        @Override public void run() {
            if (!active) return;
            if (legacyVisible()) refreshLegacy();
            ctx.main().postDelayed(this, RadarData.INTERVAL);
        }
    };
    private final Runnable lightningTick = new Runnable() {
        @Override public void run() {
            if (!active) return;
            if (legacyVisible() && !velocity) refreshLegacyLightning();
            ctx.main().postDelayed(this, 20_000L);
        }
    };
    private final Runnable overlayTick = new Runnable() {
        @Override public void run() {
            if (!active) return;
            if (!velocity && !fallback) refreshOverlays();
            ctx.main().postDelayed(this, LibreWxr.OVERLAY_INTERVAL);
        }
    };
    private final Runnable styleTimeout = this::onStyleTimeout;

    public RadarDetail(DesignContext c, DetailLook l, String initialMode) {
        this(c, l, initialMode, null);
    }

    /** DesignHost passes the widget style so overlays/basemap/timeline stay schema-configurable. */
    public RadarDetail(DesignContext c, DetailLook l, String initialMode, Style style) {
        super(c.android());
        ctx = c;
        look = l;
        config = RadarConfig.from(style);
        velocity = "velocity".equals(initialMode);
        setFocusable(false);
        setClipChildren(true);
        setClipToPadding(true);

        legacy = new LegacyView();
        legacy.setFocusable(false);
        legacy.setClickable(false);
        addView(legacy, match());

        overlay = new RadarOverlay(ctx, look);
        addView(overlay, match());

        toolbar = new LinearLayout(ctx.android());
        toolbar.setOrientation(LinearLayout.HORIZONTAL);
        toolbar.setGravity(Gravity.CENTER);
        toolbar.setClipChildren(false);
        toolbar.setPadding(px(4), px(4), px(4), px(4));
        GradientDrawable plate = new GradientDrawable();
        plate.setColor((look.panel & 0x00ffffff) | 0xcc000000);
        plate.setCornerRadius(px(10));
        plate.setStroke(Math.max(1, Math.round(px(1))), look.border);
        toolbar.setBackground(plate);
        toolbar.setFocusable(false);
        FrameLayout.LayoutParams bar = new FrameLayout.LayoutParams(
                LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT,
                Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        bar.topMargin = px(12);
        addView(toolbar, bar);
        toolbarButton("− ZOOM", () -> zoom(false));
        toolbarButton("+ ZOOM", () -> zoom(true));
        toolbarButton("MODE", () -> { setVelocity(!velocity); syncToolbar(); });
        toolbarButton("PAUSE", this::togglePlayback);
        toolbarButton("MAP", () -> setToolbarMode(false));
        syncToolbar();
        ctx.main().post(() -> setToolbarMode(true));

        if (velocity) {
            loadLegacy();
        } else {
            ensureMap();
            ctx.main().post(this::refreshMetadata);
            ctx.main().post(this::refreshOverlays);
        }
        updateVisibility();
        syncOverlay();
        schedulePlayback();
        ctx.main().postDelayed(metadataTick, LibreWxr.META_INTERVAL);
        ctx.main().postDelayed(legacyTick, RadarData.INTERVAL);
        ctx.main().postDelayed(lightningTick, 20_000L);
        ctx.main().postDelayed(overlayTick, LibreWxr.OVERLAY_INTERVAL);
    }

    @Override
    public void setWindowShape(String shape, float slant, float radius) {
        windowShape = shape == null ? "rect" : shape;
        windowSlant = slant;
        windowRadius = radius;
        invalidate();
    }

    @Override
    protected void dispatchDraw(android.graphics.Canvas c) {
        int w = getWidth(), h = getHeight();
        if (w <= 0 || h <= 0 || "rect".equals(windowShape) && windowSlant == 0f && windowRadius <= 0f) {
            super.dispatchDraw(c);
            return;
        }
        android.graphics.Path clip = new android.graphics.Path();
        float sh = "slant".equals(windowShape) ? windowSlant * h : 0f;
        float l = Math.max(0f, -sh), r = w - Math.max(0f, sh);
        clip.moveTo(l, 0);
        clip.lineTo(r, 0);
        clip.lineTo(r + sh, h);
        clip.lineTo(l + sh, h);
        clip.close();
        int save = c.save();
        c.clipPath(clip);
        super.dispatchDraw(c);
        c.restoreToCount(save);
    }

    private static LayoutParams match() {
        return new LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT);
    }

    private boolean legacyVisible() {
        return velocity || fallback || !styleReady;
    }

    private void updateVisibility() {
        // A GONE TextureView never receives layout or a Surface, so MapLibre's
        // getMapAsync and style callbacks would never arrive. Keep the map
        // mounted and VISIBLE while loading; the legacy/loading view sits above
        // it and is only hidden once the map style is ready.
        boolean showMap = !velocity && !fallback;
        boolean loading = showMap && !styleReady;
        if (mapView != null) {
            mapView.setVisibility(showMap ? VISIBLE : GONE);
        }
        legacy.setVisibility((!showMap || loading) ? VISIBLE : GONE);
        if (!showMap || loading) {
            legacy.bringToFront();
        }
        overlay.setVisibility((showMap && styleReady) ? VISIBLE : GONE);
        if (showMap && styleReady) {
            overlay.bringToFront();
        }
        // The visible control strip must stay above the map, the loading view and the legend.
        toolbar.bringToFront();
        android.util.Log.i(TAG, "visibility map=" + showMap + " loading=" + loading
                + " styleReady=" + styleReady + " fallback=" + fallback + " velocity=" + velocity);
    }

    // ---- MapLibre ------------------------------------------------------------------------------

    private void ensureMap() {
        if (mapAttempted || velocity) return;
        mapAttempted = true;
        try {
            MapLibre.getInstance(ctx.android());
            MapLibreMapOptions options = MapLibreMapOptions.createFromAttributes(ctx.android())
                    .textureMode(true)
                    .logoEnabled(false)
                    .attributionEnabled(false)
                    .compassEnabled(false)
                    .rotateGesturesEnabled(false)
                    .tiltGesturesEnabled(false)
                    .scrollGesturesEnabled(true)
                    .zoomGesturesEnabled(true)
                    .doubleTapGesturesEnabled(true)
                    .minZoomPreference(3)
                    .maxZoomPreference(12)
                    .setPrefetchesTiles(false);
            mapView = new MapView(ctx.android(), options);
            mapView.setFocusable(false);
            mapView.setFocusableInTouchMode(false);
            mapView.setClickable(false);
            addView(mapView, 1, match());
            mapView.onCreate(null);
            mapView.onStart();
            mapView.onResume();
            mapView.getMapAsync(this::onMapReady);
            ctx.main().postDelayed(styleTimeout, STYLE_TIMEOUT_MS);
        } catch (Throwable t) {
            android.util.Log.w(TAG, "Map renderer init failed", t);
            mapFailed = true;
            activateFallback("Map renderer unavailable");
        }
    }

    private void onMapReady(MapLibreMap ready) {
        android.util.Log.i(TAG, "onMapReady active=" + active + " released=" + released);
        if (!active || released) return;
        map = ready;
        try {
            map.setMinZoomPreference(3);
            map.setMaxZoomPreference(12);
            map.addOnCameraIdleListener(cameraIdle);
            map.setStyle(new org.maplibre.android.maps.Style.Builder()
                    .fromUri(LibreWxr.styleUrl(config.basemap)), this::onStyleLoaded);
        } catch (Throwable t) {
            android.util.Log.w(TAG, "Map style setup failed", t);
            mapFailed = true;
            activateFallback("Map style unavailable");
        }
    }

    private void onStyleLoaded(org.maplibre.android.maps.Style style) {
        android.util.Log.i(TAG, "onStyleLoaded active=" + active + " released=" + released);
        if (!active || released) return;
        try {
            mapStyle = style;
            addHomeLayer(style);
            addOverlayLayers(style);
            styleReady = true;
            fallback = false;
            fallbackReason = "";
            placeCamera();
            updateVisibility();
            syncWindow(true);
            pushOverlays();
            syncOverlay();
            schedulePlayback();
        } catch (Throwable t) {
            mapFailed = true;
            activateFallback("Map layers unavailable");
        }
    }

    private void placeCamera() {
        if (map == null) return;
        DesignContext.Place p = ctx.place();
        try {
            if (p != null && Double.isFinite(p.latitude) && Double.isFinite(p.longitude)) {
                map.moveCamera(CameraUpdateFactory.newLatLngZoom(
                        new LatLng(p.latitude, p.longitude), 6.25));
            } else {
                map.moveCamera(CameraUpdateFactory.zoomTo(2.5));
            }
        } catch (Throwable ignored) {
        }
    }

    private void addHomeLayer(org.maplibre.android.maps.Style style) {
        DesignContext.Place p = ctx.place();
        if (p == null || !Double.isFinite(p.latitude) || !Double.isFinite(p.longitude)) {
            rasterAnchor = ALERT_FILL;
            return;
        }
        style.addSource(new GeoJsonSource(HOME_SRC, LibreWxr.pointGeoJson(p.latitude, p.longitude)));
        CircleLayer home = new CircleLayer(HOME_LAYER, HOME_SRC);
        home.setProperties(
                PropertyFactory.circleColor(look.accent),
                PropertyFactory.circleRadius(5f),
                PropertyFactory.circleOpacity(0.95f),
                PropertyFactory.circleStrokeColor(0xF20A121B),
                PropertyFactory.circleStrokeWidth(2f));
        style.addLayer(home);
        rasterAnchor = HOME_LAYER;
    }

    private void addOverlayLayers(org.maplibre.android.maps.Style style) {
        String empty = "{\"type\":\"FeatureCollection\",\"features\":[]}";
        style.addSource(new GeoJsonSource(ALERT_SRC, empty));
        FillLayer alertFill = new FillLayer(ALERT_FILL, ALERT_SRC);
        alertFill.setProperties(
                PropertyFactory.fillColor(0x66F59E0B),
                PropertyFactory.fillOpacity(0.16f),
                PropertyFactory.fillOutlineColor(0xCCF59E0B));
        style.addLayer(alertFill);
        LineLayer alertLine = new LineLayer(ALERT_LINE, ALERT_SRC);
        alertLine.setProperties(
                PropertyFactory.lineColor(0xE6F59E0B),
                PropertyFactory.lineWidth(1.4f),
                PropertyFactory.lineOpacity(0.9f));
        style.addLayer(alertLine);

        style.addSource(new GeoJsonSource(CELL_SRC, empty));
        LineLayer motion = new LineLayer(MOTION_LAYER, CELL_SRC);
        motion.setFilter(Expression.eq(Expression.get("kind"), "motion"));
        motion.setProperties(
                PropertyFactory.lineColor(cellColor()),
                PropertyFactory.lineWidth(1.6f),
                PropertyFactory.lineOpacity(0.88f),
                PropertyFactory.lineCap(Property.LINE_CAP_ROUND));
        style.addLayer(motion);
        FillLayer arrows = new FillLayer(ARROW_LAYER, CELL_SRC);
        arrows.setFilter(Expression.eq(Expression.get("kind"), "arrow"));
        arrows.setProperties(
                PropertyFactory.fillColor(cellColor()),
                PropertyFactory.fillOpacity(0.9f));
        style.addLayer(arrows);
        CircleLayer cellsLayer = new CircleLayer(CELL_LAYER, CELL_SRC);
        cellsLayer.setFilter(Expression.eq(Expression.get("kind"), "cell"));
        cellsLayer.setProperties(
                PropertyFactory.circleColor(cellColor()),
                PropertyFactory.circleRadius(Expression.interpolate(Expression.linear(), Expression.zoom(),
                        Expression.stop(4, 4.5f), Expression.stop(8, 8f), Expression.stop(11, 11f))),
                PropertyFactory.circleOpacity(0.9f),
                PropertyFactory.circleStrokeColor(0xD90A121B),
                PropertyFactory.circleStrokeWidth(1.3f));
        style.addLayer(cellsLayer);

        style.addSource(new GeoJsonSource(LIGHTNING_SRC, empty));
        CircleLayer halo = new CircleLayer(LIGHTNING_HALO, LIGHTNING_SRC);
        halo.setProperties(
                PropertyFactory.circleColor(0xFFFFD166),
                PropertyFactory.circleRadius(Expression.interpolate(Expression.linear(), Expression.zoom(),
                        Expression.stop(4, 4f), Expression.stop(8, 7f), Expression.stop(11, 10f))),
                PropertyFactory.circleOpacity(0.16f),
                PropertyFactory.circleBlur(1.4f));
        style.addLayer(halo);
        CircleLayer core = new CircleLayer(LIGHTNING_CORE, LIGHTNING_SRC);
        core.setProperties(
                PropertyFactory.circleColor(0xFFFFE08A),
                PropertyFactory.circleRadius(Expression.interpolate(Expression.linear(), Expression.zoom(),
                        Expression.stop(4, 1.8f), Expression.stop(8, 2.8f), Expression.stop(11, 4f))),
                PropertyFactory.circleOpacity(0.95f),
                PropertyFactory.circleStrokeColor(0x66FFD166),
                PropertyFactory.circleStrokeWidth(0.6f));
        style.addLayer(core);

        applyOverlayVisibility();
    }

    private Expression cellColor() {
        return Expression.step(Expression.get("max_dbz"), Expression.literal("#7C93A8"),
                Expression.stop(20, Expression.literal("#38BDF8")),
                Expression.stop(30, Expression.literal("#22C55E")),
                Expression.stop(40, Expression.literal("#EAB308")),
                Expression.stop(50, Expression.literal("#F97316")),
                Expression.stop(60, Expression.literal("#EF4444")));
    }

    private void applyOverlayVisibility() {
        if (mapStyle == null) return;
        setVisible(ALERT_FILL, config.alerts());
        setVisible(ALERT_LINE, config.alerts());
        setVisible(CELL_LAYER, config.cells());
        setVisible(MOTION_LAYER, config.cells());
        setVisible(ARROW_LAYER, config.cells());
        setVisible(LIGHTNING_HALO, config.lightning());
        setVisible(LIGHTNING_CORE, config.lightning());
    }

    private void setVisible(String layerId, boolean visible) {
        try {
            org.maplibre.android.style.layers.Layer layer = mapStyle == null ? null : mapStyle.getLayer(layerId);
            if (layer != null) layer.setProperties(PropertyFactory.visibility(
                    visible ? Property.VISIBLE : Property.NONE));
        } catch (Throwable ignored) {
        }
    }

    private void onStyleTimeout() {
        if (!active || released || styleReady || velocity) return;
        activateFallback("Map tiles timed out");
    }

    private void activateFallback(String reason) {
        android.util.Log.w(TAG, "activateFallback: " + reason);
        fallback = true;
        fallbackReason = reason;
        styleReady = false;
        updateVisibility();
        if (data == null && !legacyLoading) loadLegacy();
        syncOverlay();
    }

    // ---- radar frame window --------------------------------------------------------------------

    private void syncWindow(boolean force) {
        if (mapStyle == null || meta == null || velocity || fallback || meta.frames.isEmpty()) return;
        frameIndex = LibreWxr.clampIndex(meta, frameIndex);
        List<Long> desired = new ArrayList<>(3);
        if (frameIndex > 0) desired.add(meta.frames.get(frameIndex - 1).timeSec);
        desired.add(meta.frames.get(frameIndex).timeSec);
        if (frameIndex + 1 < meta.frames.size()) desired.add(meta.frames.get(frameIndex + 1).timeSec);

        cancelFade();
        for (int i = 0; i < slotTime.length; i++) {
            if (slotTime[i] >= 0 && !desired.contains(slotTime[i])) clearSlot(i);
        }
        for (long time : desired) {
            if (slotIndex(time) >= 0) continue;
            int free = freeSlot();
            if (free < 0) break;
            addRaster(free, frameAt(time));
        }

        long current = meta.frames.get(frameIndex).timeSec;
        RasterLayer outgoing = layerAt(lastShownTime);
        RasterLayer incoming = layerAt(current);
        if (force || outgoing == null || incoming == null || outgoing == incoming) {
            for (int i = 0; i < slotTime.length; i++) setOpacity(slotLayer[i], slotTime[i] == current ? 1f : 0f);
            setOpacity(incoming, 1f);
        } else {
            for (int i = 0; i < slotTime.length; i++) setOpacity(slotLayer[i], slotTime[i] == lastShownTime ? 1f : 0f);
            startFade(outgoing, incoming);
        }
        lastShownTime = current;
    }

    private LibreWxr.Frame frameAt(long timeSec) {
        for (LibreWxr.Frame f : meta.frames) if (f.timeSec == timeSec) return f;
        return null;
    }

    private int slotIndex(long timeSec) {
        for (int i = 0; i < slotTime.length; i++) if (slotTime[i] == timeSec) return i;
        return -1;
    }

    private RasterLayer layerAt(long timeSec) {
        int i = slotIndex(timeSec);
        return i < 0 ? null : slotLayer[i];
    }

    private int freeSlot() {
        for (int i = 0; i < slotTime.length; i++) if (slotTime[i] < 0) return i;
        return -1;
    }

    private void addRaster(int slot, LibreWxr.Frame frame) {
        if (mapStyle == null || frame == null) return;
        try {
            String sourceId = "lwxr-r-" + frame.timeSec;
            String layerId = "lwxr-rl-" + frame.timeSec;
            // Detail overlays are GeoJSON (cells, motion, lightning), so keep the raster clean.
            // The String overload is a TileJSON/URI source; XYZ templates need a TileSet.
            RasterSource source = new RasterSource(sourceId,
                    new TileSet("2.2.0", LibreWxr.tileTemplate(frame, null, false)), 256);
            mapStyle.addSource(source);
            RasterLayer layer = new RasterLayer(layerId, sourceId);
            layer.setProperties(PropertyFactory.rasterOpacity(0f),
                    PropertyFactory.rasterFadeDuration(220f));
            mapStyle.addLayerBelow(layer, rasterAnchor);
            slotTime[slot] = frame.timeSec;
            slotSource[slot] = source;
            slotLayer[slot] = layer;
        } catch (Throwable t) {
            android.util.Log.w(TAG, "radar raster add failed for frame " + frame.timeSec, t);
        }
    }

    private void clearSlot(int slot) {
        try {
            if (mapStyle != null && slotLayer[slot] != null) mapStyle.removeLayer(slotLayer[slot]);
        } catch (Throwable ignored) {
        }
        try {
            if (mapStyle != null && slotSource[slot] != null) mapStyle.removeSource(slotSource[slot]);
        } catch (Throwable ignored) {
        }
        slotTime[slot] = -1;
        slotSource[slot] = null;
        slotLayer[slot] = null;
    }

    private void setOpacity(RasterLayer layer, float value) {
        if (layer == null) return;
        try {
            layer.setProperties(PropertyFactory.rasterOpacity(value));
        } catch (Throwable ignored) {
        }
    }

    private void startFade(RasterLayer outgoing, RasterLayer incoming) {
        ValueAnimator animator = ValueAnimator.ofFloat(0f, 1f);
        animator.setDuration(320L);
        animator.setInterpolator(new DecelerateInterpolator());
        animator.addUpdateListener(a -> {
            float f = (float) a.getAnimatedValue();
            setOpacity(outgoing, 1f - f);
            setOpacity(incoming, f);
        });
        fade = animator;
        animator.start();
    }

    private void cancelFade() {
        if (fade != null) {
            fade.cancel();
            fade = null;
        }
    }

    /** A pause or mode switch must not leave two frames blended at partial opacity. */
    private void snapWindow() {
        if (meta == null || meta.frames.isEmpty()) return;
        long current = meta.frame(frameIndex).timeSec;
        for (int i = 0; i < slotTime.length; i++) {
            setOpacity(slotLayer[i], slotTime[i] == current ? 1f : 0f);
        }
        lastShownTime = current;
    }

    private void advanceMap() {
        if (meta == null || meta.frames.isEmpty()) return;
        frameIndex = (LibreWxr.clampIndex(meta, frameIndex) + 1) % meta.frames.size();
        syncWindow(false);
        syncOverlay();
    }

    // ---- metadata and overlays -----------------------------------------------------------------

    private void refreshMetadata() {
        if (velocity || released || metaLoading) return;
        metaLoading = true;
        final int gen = generation;
        ctx.io().execute(() -> {
            String body = ctx.fetch(LibreWxr.METADATA_URL, LibreWxr.META_INTERVAL, "lwxr-meta");
            LibreWxr.Metadata next = LibreWxr.parseMetadata(body);
            ctx.main().post(() -> {
                if (!active || gen != generation || released) {
                    metaLoading = false;
                    return;
                }
                metaLoading = false;
                if (next == null) {
                    metaError = "Radar metadata unavailable";
                    if (meta == null && fallback) activateFallback("Radar metadata unavailable");
                    syncOverlay();
                    return;
                }
                metaError = "";
                long previousTime = meta != null && !meta.frames.isEmpty()
                        ? meta.frame(frameIndex).timeSec : 0;
                boolean changed = !sameFrames(meta, next);
                meta = next;
                if (previousTime > 0) frameIndex = LibreWxr.indexAtOrBefore(next, previousTime);
                else frameIndex = next.latestObservedIndex();
                if (changed) syncWindow(meta == null);
                else if (styleReady && !fallback && !velocity) syncWindow(false);
                syncOverlay();
            });
        });
    }

    private static boolean sameFrames(LibreWxr.Metadata a, LibreWxr.Metadata b) {
        if (a == null || b == null) return false;
        if (a.frames.size() != b.frames.size()) return false;
        for (int i = 0; i < a.frames.size(); i++) {
            if (a.frames.get(i).timeSec != b.frames.get(i).timeSec) return false;
        }
        return true;
    }

    private void refreshOverlays() {
        if (released || velocity || fallback || overlaysLoading) return;
        overlaysLoading = true;
        final int gen = generation;
        final boolean wantCells = config.cells();
        final boolean wantLightning = config.lightning();
        final boolean wantAlerts = config.alerts();
        final DesignContext.Place place = ctx.place();
        ctx.io().execute(() -> {
            List<LibreWxr.Cell> nextCells = null;
            LibreWxr.Lightning nextLightning = null;
            LibreWxr.Alerts nextAlerts = null;
            if (wantCells) {
                nextCells = LibreWxr.parseCells(ctx.fetch(LibreWxr.CELLS_URL, LibreWxr.OVERLAY_INTERVAL, "lwxr-cells"));
            }
            if (wantLightning) {
                nextLightning = LibreWxr.parseLightning(
                        ctx.fetch(LibreWxr.LIGHTNING_URL, LibreWxr.OVERLAY_INTERVAL, "lwxr-lightning"));
            }
            if (wantAlerts && place != null) {
                String url = LibreWxr.ALERTS_URL + String.format(Locale.US, "%.4f,%.4f",
                        place.latitude, place.longitude);
                nextAlerts = LibreWxr.parseAlerts(ctx.fetch(url, LibreWxr.OVERLAY_INTERVAL, "lwxr-alerts"));
            }
            final List<LibreWxr.Cell> cellsResult = nextCells;
            final LibreWxr.Lightning lightningResult = nextLightning;
            final LibreWxr.Alerts alertsResult = nextAlerts;
            ctx.main().post(() -> {
                if (!active || gen != generation || released) {
                    overlaysLoading = false;
                    return;
                }
                overlaysLoading = false;
                if (cellsResult != null) cells = cellsResult;
                if (lightningResult != null) lightningOverlay = lightningResult;
                if (alertsResult != null) alerts = alertsResult;
                if (alertsResult != null && alertsResult.geoJson != null) {
                    GeoJsonSource source = source(ALERT_SRC);
                    if (source != null) source.setGeoJson(alertsResult.geoJson);
                }
                pushOverlays();
                syncOverlay();
            });
        });
    }

    private void pushOverlays() {
        if (mapStyle == null) return;
        double west = -180, east = 180, south = -85, north = 85;
        try {
            if (map != null) {
                LatLngBounds bounds = map.getProjection().getVisibleRegion().latLngBounds;
                double w = bounds.getLonWest(), e = bounds.getLonEast();
                if (e > w && e - w < 359) {
                    west = w;
                    east = e;
                    south = bounds.getLatSouth();
                    north = bounds.getLatNorth();
                }
            }
        } catch (Throwable ignored) {
        }
        try {
            GeoJsonSource cellSource = source(CELL_SRC);
            if (cellSource != null && config.cells()) {
                cellSource.setGeoJson(LibreWxr.cellsGeoJson(cells, west, south, east, north));
            }
            GeoJsonSource lightningSource = source(LIGHTNING_SRC);
            if (lightningSource != null && config.lightning()) {
                lightningSource.setGeoJson(LibreWxr.lightningGeoJson(lightningOverlay, west, south, east, north));
            }
            applyOverlayVisibility();
        } catch (Throwable t) {
            overlayError = "Weather overlay unavailable";
        }
    }

    private GeoJsonSource source(String id) {
        try {
            return mapStyle == null ? null : mapStyle.getSourceAs(id);
        } catch (Throwable ignored) {
            return null;
        }
    }

    private void onCameraIdle() {
        if (!active || released || velocity || fallback) return;
        pushOverlays();
    }

    // ---- legacy IEM path -----------------------------------------------------------------------

    private void loadLegacy() {
        if (legacyLoading || released) return;
        legacyLoading = true;
        final int gen = generation;
        final String requested = velocity ? "velocity" : "reflectivity";
        final DesignContext.Place place = ctx.place();
        ctx.io().execute(() -> {
            RadarData.Snapshot snapshot = RadarData.load(ctx, place, requested, System.currentTimeMillis());
            RadarAux auxResult = "reflectivity".equals(requested)
                    ? RadarAux.load(ctx, place, System.currentTimeMillis()) : null;
            GlmEvents.Snapshot flashes = "reflectivity".equals(requested)
                    ? GlmEvents.load(ctx, place, System.currentTimeMillis()) : null;
            ctx.main().post(() -> {
                if (!active || gen != generation || released) return;
                legacyLoading = false;
                data = snapshot;
                aux = auxResult;
                if (flashes != null) {
                    lightning = flashes;
                    acceptFlashes(flashes);
                }
                legacyIndex = Math.max(0, snapshot.frames.size() - 1);
                legacy.invalidate();
                syncOverlay();
            });
        });
    }

    private void refreshLegacy() {
        if (!legacyVisible() || legacyLoading) return;
        loadLegacy();
    }

    private void refreshLegacyLightning() {
        final int gen = generation;
        final DesignContext.Place place = ctx.place();
        ctx.io().execute(() -> {
            GlmEvents.Snapshot snapshot = GlmEvents.load(ctx, place, System.currentTimeMillis());
            ctx.main().post(() -> {
                if (!active || gen != generation || released || snapshot == null) return;
                lightning = snapshot;
                acceptFlashes(snapshot);
                legacy.invalidate();
            });
        });
    }

    private void acceptFlashes(GlmEvents.Snapshot snapshot) {
        DesignContext.Place p = ctx.place();
        if (p == null || snapshot == null) return;
        long now = System.currentTimeMillis();
        for (int i = snapshot.flashes.size() - 1; i >= 0; i--) {
            GlmDecoder.Flash f = snapshot.flashes.get(i);
            GlmGate.Event event = gate.accept(f.key(), f.observedAt, now, f.latitude, f.longitude,
                    p.latitude, p.longitude);
            if (event != null) {
                flash = event;
                break;
            }
        }
    }

    private void advanceLegacy() {
        if (data == null || data.frames.isEmpty()) return;
        legacyIndex = (legacyIndex + 1) % data.frames.size();
        legacy.invalidate();
    }

    // ---- visible toolbar ---------------------------------------------------------------------

    private int px(float value) {
        return Math.max(1, Math.round(value * look.unit));
    }

    private void toolbarButton(String label, Runnable action) {
        TextView button = new TextView(ctx.android());
        button.setText(label);
        button.setTextSize(android.util.TypedValue.COMPLEX_UNIT_PX, px(15));
        button.setTypeface(look.label.typeface);
        button.setTextColor(look.text);
        button.setGravity(Gravity.CENTER);
        button.setSingleLine(true);
        button.setFocusable(true);
        button.setFocusableInTouchMode(false);
        button.setPadding(px(12), px(7), px(12), px(7));
        button.setBackground(buttonBackground(false));
        button.setOnFocusChangeListener((view, has) -> {
            button.setTextColor(has ? look.tagInk : look.text);
            button.setBackground(buttonBackground(has));
            if (has) {
                toolbarMode = true;
                toolbarIndex = toolbarButtons.indexOf(button);
            }
        });
        button.setOnClickListener(view -> action.run());
        toolbarButtons.add(button);
        toolbar.addView(button);
    }

    private GradientDrawable buttonBackground(boolean focused) {
        GradientDrawable background = new GradientDrawable();
        background.setColor(focused ? look.accent : (look.panel & 0x00ffffff) | 0x66000000);
        background.setCornerRadius(px(7));
        background.setStroke(Math.max(1, Math.round(px(1))), focused ? look.accent : look.border);
        return background;
    }

    private void syncToolbar() {
        if (toolbarButtons.size() < 5) return;
        toolbarButtons.get(2).setText(velocity ? "VELOCITY" : "REFLECTIVITY");
        toolbarButtons.get(3).setText(playing ? "PAUSE" : "PLAY");
    }

    private void setToolbarMode(boolean active) {
        toolbarMode = active;
        if (active) {
            toolbar.bringToFront();
            toolbarIndex = Math.max(0, Math.min(toolbarButtons.size() - 1, toolbarIndex));
            toolbarButtons.get(toolbarIndex).requestFocus();
        } else {
            toolbar.clearFocus();
        }
    }

    private void moveToolbar(int direction) {
        if (toolbarButtons.isEmpty()) return;
        toolbarIndex = Math.floorMod(toolbarIndex + direction, toolbarButtons.size());
        toolbarButtons.get(toolbarIndex).requestFocus();
    }

    private void activateToolbar() {
        if (toolbarButtons.isEmpty()) return;
        toolbarButtons.get(Math.max(0, Math.min(toolbarButtons.size() - 1, toolbarIndex))).performClick();
    }

    private void togglePlayback() {
        playing = !playing;
        cancelFade();
        snapWindow();
        syncOverlay();
        legacy.invalidate();
        schedulePlayback();
        syncToolbar();
    }

    // ---- keys and lifecycle --------------------------------------------------------------------

    public boolean handleKey(KeyEvent event) {
        if (event.getAction() != KeyEvent.ACTION_DOWN || released) return false;
        int code = event.getKeyCode();
        boolean repeat = event.getRepeatCount() > 0;
        switch (code) {
            case KeyEvent.KEYCODE_MENU:
                if (repeat) return true;
                setVelocity(!velocity);
                syncToolbar();
                return true;
            case KeyEvent.KEYCODE_CHANNEL_UP:
            case KeyEvent.KEYCODE_CHANNEL_DOWN:
                if (!mapReadyForKeys() || !throttle(repeat)) return true;
                zoom(code == KeyEvent.KEYCODE_CHANNEL_UP);
                return true;
            case KeyEvent.KEYCODE_BACK:
                if (toolbarMode) return false;
                setToolbarMode(true);
                return true;
            case KeyEvent.KEYCODE_DPAD_CENTER:
            case KeyEvent.KEYCODE_ENTER:
                if (repeat) return true;
                if (toolbarMode) {
                    activateToolbar();
                } else {
                    togglePlayback();
                }
                return true;
            case KeyEvent.KEYCODE_DPAD_LEFT:
            case KeyEvent.KEYCODE_DPAD_RIGHT:
            case KeyEvent.KEYCODE_DPAD_UP:
            case KeyEvent.KEYCODE_DPAD_DOWN:
                if (toolbarMode) {
                    if (repeat) return true;
                    moveToolbar(code == KeyEvent.KEYCODE_DPAD_LEFT
                            || code == KeyEvent.KEYCODE_DPAD_UP ? -1 : 1);
                } else if (mapReadyForKeys()) {
                    if (!throttle(repeat)) return true;
                    pan(code, repeat);
                } else if (!repeat) {
                    scrubLegacy(code);
                }
                return true;
            default:
                return false;
        }
    }

    private boolean mapReadyForKeys() {
        return !velocity && !fallback && styleReady && map != null;
    }

    private boolean throttle(boolean repeat) {
        if (!repeat) return true;
        long now = SystemClock.uptimeMillis();
        if (now - lastPanAt < PAN_REPEAT_MS) return false;
        lastPanAt = now;
        return true;
    }

    private void pan(int code, boolean repeat) {
        try {
            int dx = code == KeyEvent.KEYCODE_DPAD_LEFT ? -1 : code == KeyEvent.KEYCODE_DPAD_RIGHT ? 1 : 0;
            int dy = code == KeyEvent.KEYCODE_DPAD_UP ? -1 : code == KeyEvent.KEYCODE_DPAD_DOWN ? 1 : 0;
            float step = Math.min(getWidth(), getHeight()) * 0.1f;
            PointF center = new PointF(getWidth() / 2f, getHeight() / 2f);
            LatLng target = map.getProjection().fromScreenLocation(
                    new PointF(center.x + dx * step, center.y + dy * step));
            if (target == null) return;
            if (repeat) map.moveCamera(CameraUpdateFactory.newLatLng(target));
            else map.animateCamera(CameraUpdateFactory.newLatLng(target), 180);
        } catch (Throwable ignored) {
        }
    }

    private void zoom(boolean in) {
        try {
            map.animateCamera(in ? CameraUpdateFactory.zoomIn() : CameraUpdateFactory.zoomOut(), 160);
        } catch (Throwable ignored) {
        }
    }

    private void scrubLegacy(int code) {
        if (data == null || data.frames.isEmpty()) return;
        if (code == KeyEvent.KEYCODE_DPAD_LEFT || code == KeyEvent.KEYCODE_DPAD_RIGHT) {
            playing = false;
            legacyIndex = Math.max(0, Math.min(data.frames.size() - 1,
                    legacyIndex + (code == KeyEvent.KEYCODE_DPAD_LEFT ? -1 : 1)));
            legacy.invalidate();
        }
    }

    private void setVelocity(boolean next) {
        if (velocity == next) return;
        velocity = next;
        generation++;
        fallback = false;
        legacyLoading = false;
        cancelFade();
        snapWindow();
        if (velocity) {
            if (mapView != null) mapView.setVisibility(GONE);
            legacyIndex = 0;
            loadLegacy();
        } else {
            if (!mapAttempted) ensureMap();
            if (mapFailed) activateFallback("Map renderer unavailable");
            else if (styleReady) fallback = false;
            if (meta != null) frameIndex = LibreWxr.clampIndex(meta, frameIndex);
        }
        updateVisibility();
        syncOverlay();
        schedulePlayback();
        if (!velocity) {
            refreshMetadata();
            refreshOverlays();
        }
    }

    private void schedulePlayback() {
        if (!active || released) return;
        ctx.main().removeCallbacks(playback);
        ctx.main().postDelayed(playback, legacyVisible() ? 900L : config.frameDelayMs());
    }

    private void syncOverlay() {
        if (overlay == null) return;
        overlay.meta = meta;
        overlay.index = frameIndex;
        overlay.config = config;
        overlay.playing = playing;
        overlay.stale = LibreWxr.stale(meta, System.currentTimeMillis());
        overlay.nowcast = meta != null && !meta.frames.isEmpty()
                && meta.frame(frameIndex).nowcast;
        DesignContext.Place p = ctx.place();
        overlay.place = p == null ? "" : p.name == null ? "" : p.name;
        String note = LibreWxr.staleNote(meta, System.currentTimeMillis());
        if (note.isEmpty() && !metaError.isEmpty()) note = metaError;
        if (!fallbackReason.isEmpty() && fallback) note = fallbackReason;
        overlay.staleNote = note;
        overlay.error = meta == null ? (metaError.isEmpty() ? "" : metaError) : overlayError;
        overlay.cellsOn = config.cells();
        overlay.lightningOn = config.lightning();
        overlay.alert = alerts == null ? null : alerts.headline;
        overlay.refresh();
    }

    public void release() {
        if (released) return;
        released = true;
        active = false;
        generation++;
        ctx.main().removeCallbacks(playback);
        ctx.main().removeCallbacks(metadataTick);
        ctx.main().removeCallbacks(legacyTick);
        ctx.main().removeCallbacks(lightningTick);
        ctx.main().removeCallbacks(overlayTick);
        ctx.main().removeCallbacks(styleTimeout);
        cancelFade();
        if (map != null) {
            try {
                map.removeOnCameraIdleListener(cameraIdle);
            } catch (Throwable ignored) {
            }
        }
        if (mapView != null) {
            try {
                mapView.onPause();
            } catch (Throwable ignored) {
            }
            try {
                mapView.onStop();
            } catch (Throwable ignored) {
            }
            try {
                mapView.onDestroy();
            } catch (Throwable ignored) {
            }
        }
        map = null;
        mapStyle = null;
        mapView = null;
        for (int i = 0; i < slotTime.length; i++) {
            slotTime[i] = -1;
            slotSource[i] = null;
            slotLayer[i] = null;
        }
        data = null;
        aux = null;
        lightning = null;
        removeAllViews();
    }

    @Override
    protected void onDetachedFromWindow() {
        super.onDetachedFromWindow();
        if (active) release();
    }

    private final class LegacyView extends View {
        LegacyView() {
            super(ctx.android());
        }

        @Override protected void onDraw(Canvas c) {
            super.onDraw(c);
            RadarCanvas.draw(c, getWidth(), getHeight(), ctx, ctx.place(), data, aux, lightning,
                    flash, data == null || data.frames.isEmpty() ? 0 : legacyIndex,
                    true, playing, look.text, look.muted, look.accent);
        }
    }
}
