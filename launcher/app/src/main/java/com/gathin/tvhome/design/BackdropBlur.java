package com.gathin.tvhome.design;

import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.PorterDuff;
import android.graphics.RenderEffect;
import android.graphics.RenderNode;
import android.graphics.Shader;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.view.PixelCopy;
import android.view.SurfaceView;
import android.view.View;

import com.gathin.tvhome.design.glass.CardGlassMath;

import java.util.LinkedHashMap;
import java.util.Map;

/**
 * Shared, low-resolution backdrop snapshot for real per-card backdrop blur. It captures only the
 * design's background layer (a SurfaceView shader buffer, or the backdrop view), never the cards
 * above it, so it cannot recursively blur itself. One snapshot is reused by every card; each
 * authored radius gets a small cached RenderNode blur. API 31+ only; older devices keep the
 * authored body opacity without claiming a blur.
 */
public final class BackdropBlur {
    private static final int SNAPSHOT_WIDTH = 480;
    private static final int MAX_NODES = 8;
    private static final long DEFAULT_INTERVAL_MS = 250;

    private final View source;
    private final boolean surface;
    private final java.util.List<View> decorations;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
    private final Map<Integer, RenderNode> nodes = new LinkedHashMap<>();
    private final int[] cardLocation = new int[2];
    private final int[] sourceLocation = new int[2];

    private Bitmap snapshot;
    private Canvas snapshotCanvas;
    private boolean running;
    private boolean capturing;
    private long intervalMs = DEFAULT_INTERVAL_MS;
    private int width, height;
    private final View.OnLayoutChangeListener layoutListener = (v, l, t, r, b, ol, ot, or, ob) -> {
        if (running && (snapshot == null || width != v.getWidth() || height != v.getHeight())) {
            capture();
        }
    };

    public BackdropBlur(View source, boolean surface, java.util.List<View> decorations) {
        this.source = source;
        this.surface = surface;
        this.decorations = decorations == null ? java.util.List.of() : decorations;
    }

    public boolean supported() {
        return Build.VERSION.SDK_INT >= 31 && source != null;
    }

    public void start(long intervalMs) {
        this.intervalMs = Math.max(120, Math.min(2000, intervalMs));
        if (!supported() || running) return;
        running = true;
        source.addOnLayoutChangeListener(layoutListener);
        // The host may start before first layout. Retry after the view is attached and laid out.
        source.post(this::capture);
        capture();
        schedule();
    }

    public void stop() {
        running = false;
        source.removeOnLayoutChangeListener(layoutListener);
        handler.removeCallbacksAndMessages(null);
        for (RenderNode node : nodes.values()) {
            try { node.discardDisplayList(); } catch (RuntimeException ignored) { }
        }
        nodes.clear();
        // Never recycle while a PixelCopy callback may still reference the buffer.
        snapshot = null;
        snapshotCanvas = null;
    }

    private void schedule() {
        if (running) handler.postDelayed(this::tick, intervalMs);
    }

    private void tick() {
        if (!running) return;
        capture();
        schedule();
    }

    private void capture() {
        if (!running || capturing || source == null) return;
        int sw = source.getWidth(), sh = source.getHeight();
        if (sw <= 0 || sh <= 0) return;
        if (snapshot == null || width != sw || height != sh) {
            width = sw;
            height = sh;
            int nw = Math.min(SNAPSHOT_WIDTH, Math.max(160, sw / 3));
            int nh = Math.max(1, Math.round(sh * nw / (float) sw));
            snapshot = Bitmap.createBitmap(nw, nh, Bitmap.Config.ARGB_8888);
            snapshotCanvas = new Canvas(snapshot);
            nodes.clear();
        }
        if (surface && source instanceof SurfaceView view) {
            capturing = true;
            try {
                PixelCopy.request(view, snapshot, result -> {
                    capturing = false;
                    if (result == PixelCopy.SUCCESS && running) {
                        drawDecorations();
                        rebuildNodes();
                    }
                }, handler);
            } catch (RuntimeException error) {
                capturing = false;
            }
            return;
        }
        snapshotCanvas.drawColor(Color.TRANSPARENT, PorterDuff.Mode.CLEAR);
        snapshotCanvas.save();
        snapshotCanvas.scale(snapshot.getWidth() / (float) sw, snapshot.getHeight() / (float) sh);
        source.draw(snapshotCanvas);
        snapshotCanvas.restore();
        drawDecorations();
        rebuildNodes();
    }

    /** Background canvases before the glass cards; never the card widgets themselves. */
    private void drawDecorations() {
        if (snapshotCanvas == null) return;
        int[] sourceAt = new int[2];
        source.getLocationInWindow(sourceAt);
        snapshotCanvas.save();
        snapshotCanvas.scale(snapshot.getWidth() / (float) Math.max(1, source.getWidth()),
                snapshot.getHeight() / (float) Math.max(1, source.getHeight()));
        for (View view : decorations) {
            if (view == null || view.getVisibility() != View.VISIBLE
                    || view.getWidth() <= 0 || view.getHeight() <= 0) continue;
            int[] at = new int[2];
            view.getLocationInWindow(at);
            snapshotCanvas.save();
            snapshotCanvas.translate(at[0] - sourceAt[0], at[1] - sourceAt[1]);
            view.draw(snapshotCanvas);
            snapshotCanvas.restore();
        }
        snapshotCanvas.restore();
    }

    private void rebuildNodes() {
        for (RenderNode node : nodes.values()) {
            try { node.discardDisplayList(); } catch (RuntimeException ignored) { }
        }
        nodes.clear();
    }

    private RenderNode node(float radius) {
        int key = Math.max(1, Math.round(radius * 2f));
        RenderNode cached = nodes.get(key);
        if (cached != null) return cached;
        if (nodes.size() >= MAX_NODES) {
            Integer oldest = nodes.keySet().iterator().next();
            RenderNode drop = nodes.remove(oldest);
            if (drop != null) drop.discardDisplayList();
        }
        RenderNode node = new RenderNode("remotif-card-blur-" + key);
        float nodeRadius = CardGlassMath.nodeBlur(radius, source.getWidth(), snapshot.getWidth());
        RenderEffect effect = RenderEffect.createBlurEffect(nodeRadius, nodeRadius, Shader.TileMode.CLAMP);
        node.setRenderEffect(effect);
        Canvas canvas = node.beginRecording(snapshot.getWidth(), snapshot.getHeight());
        canvas.drawBitmap(snapshot, 0, 0, paint);
        node.endRecording();
        nodes.put(key, node);
        return node;
    }

    /**
     * Draws the shared blurred backdrop clipped to the card's own path. The card's window
     * position selects the matching part of the snapshot; foreground content is drawn after this
     * call and keeps its own full alpha.
     */
    public void draw(Canvas canvas, View card, Path clip, float radius) {
        if (!supported() || card == null) return;
        if (snapshot == null || snapshot.isRecycled()) {
            // Layout may complete after the timed capture. Take the first usable snapshot now.
            capture();
            if (snapshot == null || snapshot.isRecycled()) return;
        }
        RenderNode node = nodes.get(Math.max(1, Math.round(radius * 2f)));
        if (node == null) {
            if (radius <= 0) return;
            node = node(radius);
        }
        card.getLocationInWindow(cardLocation);
        source.getLocationInWindow(sourceLocation);
        canvas.save();
        canvas.clipPath(clip);
        canvas.translate(sourceLocation[0] - cardLocation[0], sourceLocation[1] - cardLocation[1]);
        canvas.scale(source.getWidth() / (float) snapshot.getWidth(),
                source.getHeight() / (float) snapshot.getHeight());
        canvas.drawRenderNode(node);
        canvas.restore();
    }
}
