package com.gathin.tvhome.design;

import android.app.Activity;
import android.content.Context;
import android.content.res.Resources;
import android.graphics.Bitmap;
import android.graphics.Outline;
import android.graphics.Path;
import android.graphics.RenderEffect;
import android.graphics.Shader;
import android.graphics.drawable.GradientDrawable;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.Process;
import android.provider.Settings;
import android.util.Log;
import android.view.FocusFinder;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewOutlineProvider;
import android.view.ViewTreeObserver;
import android.widget.FrameLayout;
import android.widget.TextView;

import com.gathin.tvhome.R;
import com.gathin.tvhome.SystemActions;
import com.gathin.tvhome.core.doc.Background;
import com.gathin.tvhome.core.doc.FontSpec;
import com.gathin.tvhome.core.doc.Source;
import com.gathin.tvhome.core.doc.Surface;
import com.gathin.tvhome.core.doc.ThemeDocument;
import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.core.focus.FocusEngine;
import com.gathin.tvhome.core.geom.DeviceRect;
import com.gathin.tvhome.core.geom.Dir;
import com.gathin.tvhome.core.geom.Geometry;
import com.gathin.tvhome.core.home.HomeLayout;
import com.gathin.tvhome.core.spec.Axis;
import com.gathin.tvhome.design.shader.Atmosphere;
import com.gathin.tvhome.design.performance.PerformanceHud;
import com.gathin.tvhome.design.shader.ShaderBackdrop;
import com.gathin.tvhome.design.shader.ShaderConfig;
import com.gathin.tvhome.design.alerts.AlertPreferenceStore;
import com.gathin.tvhome.design.alerts.AlertRuntime;
import com.gathin.tvhome.design.widgets.WeatherData;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;

import java.lang.ref.WeakReference;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.concurrent.Executor;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;

/**
 * Renders one surface ({@code home} or {@code screensaver}) of a design document into a
 * {@link DesignSurface} and is the {@link DesignContext} its widgets use (docs/designs.md).
 *
 * <p>Layers, bottom to top: background (color, gradient, sky or image source), scrim and
 * vignette, ambient overlay, then each visible widget in {@code z} order. Every widget sits in a
 * slot at its scaled rect (entrance motion), inside a styled panel (background, border, radius,
 * padding, opacity, shadow; ambient and loop motion).
 *
 * <p>{@link #start()} and {@link #stop()} follow the Activity or dream: stop ends every
 * animation, tick, fetch callback and frame callback; {@link #release()} also drops the views and
 * the worker threads.
 */
public final class DesignHost implements DesignContext {
    private static final String TAG = "DesignHost";
    private static final Set<String> FOCUS_TYPES = Collections.unmodifiableSet(
            new LinkedHashSet<>(Arrays.asList("dock", "applist", "system")));

    private final Context context;
    private final DesignSurface surface;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final ThreadPoolExecutor pool;
    private final Executor io;
    private final DesignApps apps;

    private ThemeDocument doc;
    private String surfaceName = "home";
    private boolean screensaver;
    private int widthPx, heightPx;
    private float scale = 1f;

    private final List<Entry> entries = new ArrayList<>();
    private final Map<String, Entry> byId = new HashMap<>();
    private final Map<String, Font> fonts = new HashMap<>();
    private MotionSpec motion;
    private DetailSpec detailSpec;
    private DetailLayer detail;
    private Entry detailEntry;
    private DesignWidget detailWidget;
    private com.gathin.tvhome.design.widgets.RadarDetail radarDetail;
    private com.gathin.tvhome.design.widgets.MoonDetail moonDetail;
    private com.gathin.tvhome.design.widgets.CalendarDetail calendarDetail;
    private List<Object> detailTicks;
    private FocusMotion focusMotion;
    private EntranceMotion entrance;
    private AmbientTicker ticker;
    private SourceHub sources;
    private BackdropView backdrop;
    private ShaderBackdrop shaderBackdrop;
    private BackdropBlur backdropBlur;
    private ScrimView scrim;
    private PerformanceHud performanceHud;
    private AlertRuntime alertRuntime;
    private Place place;
    private boolean placeRead;

    /** Ticks registered while stopped (at build) persist; those registered while started end with stop(). */
    private final Set<Runnable> minuteTicks = new LinkedHashSet<>();
    private final Set<Runnable> secondTicks = new LinkedHashSet<>();
    private final Set<Runnable> sessionMinuteTicks = new LinkedHashSet<>();
    private final Set<Runnable> sessionSecondTicks = new LinkedHashSet<>();
    /** {@link #onFrame} subscribers of this session: each ticks on every {@code every}-th vsync. */
    private final List<FrameTick> frameTicks = new ArrayList<>();
    private boolean frameClockRunning;
    private long vsyncs;

    private record FrameTick(int every, Runnable tick) {}

    private final android.view.Choreographer.FrameCallback frameClock = new android.view.Choreographer.FrameCallback() {
        @Override
        public void doFrame(long frameTimeNanos) {
            if (!started || frameTicks.isEmpty()) {
                frameClockRunning = false;
                return;
            }
            vsyncs++;
            for (int i = 0; i < frameTicks.size(); i++) {
                FrameTick f = frameTicks.get(i);
                if (vsyncs % f.every() == 0) f.tick().run();
            }
            android.view.Choreographer.getInstance().postFrameCallback(this);
        }
    };
    private boolean started;
    private boolean starting;
    private boolean released;
    private boolean initialFocusDone;
    private WeakReference<View> lastFocused = new WeakReference<>(null);

    private final Runnable minuteRunner = new Runnable() {
        @Override
        public void run() {
            if (!started) return;
            runAll(minuteTicks, sessionMinuteTicks);
            scheduleMinute();
        }
    };

    private final Runnable secondRunner = new Runnable() {
        @Override
        public void run() {
            if (!started) return;
            runAll(secondTicks, sessionSecondTicks);
            scheduleSecond();
        }
    };

    /** One placed widget. */
    private static final class Entry {
        final WidgetNode node;
        final DesignWidget widget;
        final FrameLayout slot;
        final FrameLayout panel;
        final DeviceRect rect;
        final MotionSpec.WidgetMotion motion;
        final Style style;
        final float phase;
        /** Opens a detail window: the slot itself is a focusable card. */
        final boolean card;

        Entry(WidgetNode node, DesignWidget widget, FrameLayout slot, FrameLayout panel, DeviceRect rect,
                MotionSpec.WidgetMotion motion, Style style, float phase, boolean card) {
            this.node = node;
            this.widget = widget;
            this.slot = slot;
            this.panel = panel;
            this.rect = rect;
            this.motion = motion;
            this.style = style;
            this.phase = phase;
            this.card = card;
        }
    }

    public DesignHost(Context context, DesignSurface surface) {
        this.context = context;
        this.surface = surface;
        surface.attach(this);
        pool = new ThreadPoolExecutor(3, 3, 20, TimeUnit.SECONDS, new LinkedBlockingQueue<>(), runnable -> {
            Thread thread = new Thread(() -> {
                Process.setThreadPriority(Process.THREAD_PRIORITY_BACKGROUND);
                runnable.run();
            }, "remotif-design-io");
            thread.setDaemon(true);
            return thread;
        });
        // Idle workers exit, so a stopped Home holds no threads.
        pool.allowCoreThreadTimeOut(true);
        io = task -> {
            if (released) return;
            try {
                pool.execute(task);
            } catch (RuntimeException ignored) {
                // Shut down between the check and the submit.
            }
        };
        apps = new DesignApps(context);
    }

    public ThemeDocument current() {
        return doc;
    }

    public String surfaceName() {
        return surfaceName;
    }

    /** Renders {@code surfaceName} of {@code document}; keeps running if the host was started. */
    public void show(ThemeDocument document, String surfaceName, boolean screensaver) {
        boolean wasStarted = started;
        stop();
        this.doc = screensaver ? DesignStore.withScreensaver(document) : document;
        this.surfaceName = surfaceName;
        this.screensaver = screensaver;
        build();
        if (wasStarted) start();
    }

    // ---- lifecycle ----------------------------------------------------------------------------

    public void start() {
        if (started || released || doc == null) return;
        if (stinger != null) stinger.cancel();
        started = true;
        starting = true;
        apps.invalidate();
        for (Entry e : entries) {
            try {
                e.widget.start();
            } catch (RuntimeException err) {
                Log.w(TAG, "widget " + e.node.id() + " failed to start", err);
            }
        }
        applyTextGlow();
        sources.start();
        starting = false;
        runAll(minuteTicks, sessionMinuteTicks);
        scheduleMinute();
        if (!secondTicks.isEmpty() || !sessionSecondTicks.isEmpty()) scheduleSecond();
        boolean animations = animatorScale() > 0f;
        if (animations && !ticker.isEmpty()) ticker.start();
        if (animations) playEntrances();
        if (shaderBackdrop != null) shaderBackdrop.resumeShader();
        if (performanceHud == null
                && TvOptions.get(context, TvOptions.PERFORMANCE_HUD, "off").equals("on")) {
            performanceHud = PerformanceHud.attach(context, surface, true);
        }
        if (backdropBlur != null) backdropBlur.start(animatorScale() > 0f ? 250 : 1000);
        if (alertRuntime == null) alertRuntime = AlertRuntime.attach(this, surface);
        alertRuntime.updatePreferences(AlertPreferenceStore.read(context).preferences());
        alertRuntime.start();
        if (!screensaver) whenLaidOut(this::restoreFocus);
    }

    public void stop() {
        if (!started) return;
        started = false;
        if (alertRuntime != null) alertRuntime.stop();
        dismissDetail();
        releaseWarm();
        if (shaderBackdrop != null) shaderBackdrop.pauseShader();
        if (performanceHud != null) {
            performanceHud.detach();
            performanceHud = null;
        }
        if (backdropBlur != null) backdropBlur.stop();
        if (entrance != null) entrance.finish();
        if (ticker != null) ticker.stop();
        main.removeCallbacks(minuteRunner);
        main.removeCallbacks(secondRunner);
        for (Entry e : entries) {
            try {
                e.widget.stop();
            } catch (RuntimeException err) {
                Log.w(TAG, "widget " + e.node.id() + " failed to stop", err);
            }
        }
        if (sources != null) sources.stop();
        if (backdrop != null) backdrop.stopFade();
        sessionMinuteTicks.clear();
        sessionSecondTicks.clear();
        frameTicks.clear();
        android.view.Choreographer.getInstance().removeFrameCallback(frameClock);
        frameClockRunning = false;
        main.removeCallbacksAndMessages(null);
    }

    /** Stops, removes every view and lets the worker threads go. The host cannot be reused. */
    public void release() {
        stop();
        released = true;
        alertRuntime = null;
        if (atmosObserver != null) {
            try {
                context.getContentResolver().unregisterContentObserver(atmosObserver);
            } catch (RuntimeException ignored) {
            }
            atmosObserver = null;
        }
        if (performanceHud != null) {
            performanceHud.detach();
            performanceHud = null;
        }
        if (backdropBlur != null) {
            backdropBlur.stop();
            backdropBlur = null;
        }
        if (shaderBackdrop != null) {
            shaderBackdrop.release();
            shaderBackdrop = null;
        }
        surface.removeAllViews();
        entries.clear();
        byId.clear();
        minuteTicks.clear();
        secondTicks.clear();
        pool.shutdownNow();
        surface.attach(null);
    }

    void onSurfaceSize(int w, int h) {
        if (doc == null || released) return;
        if (Math.abs(w - widthPx) > 1 || Math.abs(h - heightPx) > 1) {
            boolean wasStarted = started;
            stop();
            build();
            if (wasStarted) start();
        }
    }

    private float animatorScale() {
        try {
            return Settings.Global.getFloat(context.getContentResolver(), Settings.Global.ANIMATOR_DURATION_SCALE, 1f);
        } catch (RuntimeException e) {
            return 1f;
        }
    }

    // ---- build --------------------------------------------------------------------------------

    private void build() {
        dismissDetail();
        releaseWarm();
        if (performanceHud != null) {
            performanceHud.detach();
            performanceHud = null;
        }
        if (backdropBlur != null) {
            backdropBlur.stop();
            backdropBlur = null;
        }
        if (shaderBackdrop != null) {
            shaderBackdrop.release();
            shaderBackdrop = null;
        }
        surface.removeAllViews();
        entries.clear();
        byId.clear();
        fonts.clear();
        minuteTicks.clear();
        secondTicks.clear();
        initialFocusDone = false;
        lastFocused = new WeakReference<>(null);
        placeRead = false;
        Resources res = context.getResources();
        widthPx = surface.getWidth() > 0 ? surface.getWidth() : res.getDisplayMetrics().widthPixels;
        heightPx = surface.getHeight() > 0 ? surface.getHeight() : res.getDisplayMetrics().heightPixels;
        scale = widthPx / (float) Geometry.CANVAS_WIDTH;

        Surface s = doc.surface(surfaceName).orElse(null);
        JsonElement surfaceMotion = s == null ? null : s.extra().get("motion");
        motion = MotionSpec.resolve(doc.theme().extra().get("motion"), surfaceMotion);
        detailSpec = DetailSpec.of(doc);
        if (!screensaver) UiSounds.get(context).configure(doc);
        int focusColor = color(motion.focus.color == null ? "accent" : motion.focus.color, 0xFFFFFFFF);
        focusMotion = new FocusMotion(motion.focus, focusColor,
                motion.focus.borderColor == null ? focusColor : color(motion.focus.borderColor, focusColor), scale);
        entrance = new EntranceMotion(scale);
        ticker = new AmbientTicker();
        sources = new SourceHub(context, doc.sources(), io, main, Math.max(1280, Math.min(2560, widthPx)));
        surface.setDescendantFocusability(screensaver ? ViewGroup.FOCUS_BLOCK_DESCENDANTS : ViewGroup.FOCUS_AFTER_DESCENDANTS);

        buildBackground(s == null ? null : s.background());
        buildShaderBackdrop();

        List<WidgetNode> nodes = new ArrayList<>();
        for (WidgetNode node : doc.widgets(surfaceName)) if (node.visible()) nodes.add(node);
        // Stable: equal z keeps document order.
        Collections.sort(nodes, (a, b) -> Integer.compare(a.z(), b.z()));
        int index = 0;
        for (WidgetNode node : nodes) {
            Entry entry = placeWidget(node, index++);
            if (entry == null) continue;
            entries.add(entry);
            byId.put(node.id(), entry);
        }
        if (usesBackdropBlur()) {
            View source = shaderBackdrop != null ? shaderBackdrop : backdrop;
            if (source != null) {
                List<View> decorations = new ArrayList<>();
                for (Entry entry : entries) {
                    if (entry.widget.backdropDecoration() && entry.widget.view() != null) {
                        decorations.add(entry.widget.view());
                    }
                }
                backdropBlur = new BackdropBlur(source, shaderBackdrop != null, decorations);
                backdropBlur.start(animatorScale() > 0f ? 250 : 1000);
            }
        }
        if (TvOptions.get(context, TvOptions.PERFORMANCE_HUD, "off").equals("on")) {
            performanceHud = PerformanceHud.attach(context, surface, true);
        }
        registerAmbientMotion();
    }

    private Entry placeWidget(WidgetNode node, int index) {
        if (node.rect() == null) return null;
        DesignWidget widget;
        Style style;
        try {
            widget = Widgets.create(node, this);
            if (widget == null || widget.view() == null) return null;
            style = new Style(node, this);
        } catch (RuntimeException err) {
            Log.w(TAG, "widget " + node.id() + " (" + node.typeName() + ") could not be built", err);
            return null;
        }
        DeviceRect rect = Geometry.scaleRect(node.rect(), widthPx, 1, 1);
        boolean card = !screensaver && detailSpec.opens(node);
        DetailSpec.CardShape shape = card ? DetailSpec.cardShape(node) : null;
        FrameLayout slot = card
                ? new CardSlot(context, shape == null ? null : shape.points(),
                        shape != null && shape.paintedElsewhere(), scale, style.radius)
                : new FrameLayout(context);
        slot.setClipChildren(false);
        slot.setClipToPadding(false);
        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(rect.width(), rect.height());
        lp.leftMargin = rect.left();
        lp.topMargin = rect.top();
        surface.addView(slot, lp);
        pose(slot, node.extra().get("transform"), rect);

        FrameLayout panel = new FrameLayout(context);
        panel.setClipChildren(false);
        panel.setClipToPadding(false);
        stylePanel(panel, style, node.typeName().equals("image"));
        slot.addView(panel, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        View content = widget.view();
        if (content.getParent() instanceof ViewGroup) ((ViewGroup) content.getParent()).removeView(content);
        panel.addView(content, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        MotionSpec.WidgetMotion wm = MotionSpec.widget(node.extra().get("motion"));
        if (card) {
            boolean weather = DetailSpec.kind(node).equals("weather");
            boolean moon = DetailSpec.kind(node).equals("moon");
            slot.setOnFocusChangeListener((v, has) -> {
                if (has && weather) com.gathin.tvhome.design.widgets.WeatherDetail.prefetch(this);
                if (has && moon) com.gathin.tvhome.design.widgets.MoonDetail.prefetch(this);
                cardFocused(v, has);
            });
            slot.setFocusable(true);
            slot.setDescendantFocusability(ViewGroup.FOCUS_BLOCK_DESCENDANTS);
            attachFocus(slot, style.color, 0);
        }
        return new Entry(node, widget, slot, panel, rect, wm, style, index * 1.7f, card);
    }

    /**
     * A widget's {@code transform}: a 3-D pose for its whole slot. {@code rotateX}/{@code rotateY}
     * tilt it in perspective (degrees, ±80), {@code rotate} turns it in the screen plane,
     * {@code pivotX}/{@code pivotY} are fractions of its rect, and {@code perspective} is the
     * viewer's distance in canvas units (default 1600; smaller is more dramatic). A tilted widget
     * draws inside its rect (the layer clips there); focus rings and stingers are drawn above it.
     */
    private void pose(View slot, JsonElement value, DeviceRect rect) {
        if (value == null || !value.isJsonObject()) return;
        Map<String, JsonElement> t = value.getAsJsonObject().asMap();
        slot.setPivotX(rect.width() * (float) Math.max(-2, Math.min(3, num(t, "pivotX", 0.5))));
        slot.setPivotY(rect.height() * (float) Math.max(-2, Math.min(3, num(t, "pivotY", 0.5))));
        slot.setRotationX((float) Math.max(-80, Math.min(80, num(t, "rotateX", 0))));
        slot.setRotationY((float) Math.max(-80, Math.min(80, num(t, "rotateY", 0))));
        slot.setRotation((float) num(t, "rotate", 0));
        // View camera distance is in units of 1/72 inch at the display's density.
        float perspective = (float) Math.max(200, Math.min(20000, num(t, "perspective", 1600))) * scale;
        slot.setCameraDistance(perspective * context.getResources().getDisplayMetrics().densityDpi / 72f);
        // Drawn flat into a GPU layer that is then projected: under a perspective matrix the
        // renderer could not cache path geometry or glows, and would rasterize them every frame.
        if (slot.getRotationX() != 0f || slot.getRotationY() != 0f) slot.setLayerType(View.LAYER_TYPE_HARDWARE, null);
    }

    /** Panel: fill, border, radius clip, padding, opacity and a soft colored shadow. */
    private void stylePanel(FrameLayout panel, Style style, boolean clipContent) {
        boolean fill = (style.background >>> 24) != 0;
        boolean stroke = style.borderWidth > 0 && (style.border >>> 24) != 0;
        if (fill || stroke) {
            GradientDrawable bg = new GradientDrawable();
            bg.setColor(style.background);
            bg.setCornerRadius(style.radius);
            if (stroke) bg.setStroke(Math.max(1, Math.round(style.borderWidth)), style.border);
            panel.setBackground(bg);
        }
        int pad = Math.round(style.padding);
        panel.setPadding(pad, pad, pad, pad);
        // Only a filled image panel clips to its radius: other widgets draw inside their padding,
        // and an outline clip is recomposited every frame while a shader animates beneath it.
        // Rotated shapes and focus scale must overflow anyway.
        if (style.radius > 0 && fill && clipContent) {
            final float radius = style.radius;
            panel.setOutlineProvider(new ViewOutlineProvider() {
                @Override
                public void getOutline(View view, Outline outline) {
                    float r = Math.min(radius, Math.min(view.getWidth(), view.getHeight()) / 2f);
                    outline.setRoundRect(0, 0, view.getWidth(), view.getHeight(), r);
                    outline.setAlpha(1f);
                }
            });
            panel.setClipToOutline(true);
        }
        panel.setAlpha(style.opacity);
        if ((style.shadow >>> 24) != 0 && fill) {
            panel.setElevation(16f * scale);
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                panel.setOutlineAmbientShadowColor(style.shadow);
                panel.setOutlineSpotShadowColor(style.shadow);
            }
        }
    }

    /** A shadow on a transparent panel is a glow behind its text instead. */
    private void applyTextGlow() {
        for (Entry e : entries) {
            if ((e.style.shadow >>> 24) == 0 || (e.style.background >>> 24) != 0) continue;
            glow(e.widget.view(), e.style.shadow);
        }
    }

    private void glow(View view, int color) {
        if (view instanceof TextView) {
            ((TextView) view).setShadowLayer(18f * scale, 0f, 2f * scale, color);
        } else if (view instanceof ViewGroup) {
            ViewGroup g = (ViewGroup) view;
            for (int i = 0; i < g.getChildCount(); i++) glow(g.getChildAt(i), color);
        }
    }

    // ---- background ---------------------------------------------------------------------------

    private void buildBackground(Background bg) {
        Source source = bg == null ? null : sources.definition(bg.source());
        Map<String, JsonElement> extra = bg == null ? Collections.emptyMap() : bg.extra();
        backdrop = new BackdropView(context, scale);
        String type = source == null ? "solid" : source.typeName().toLowerCase(Locale.ROOT);
        switch (type) {
            case "solid" -> backdrop.solid(color(SourceHub.string(source, "color"), 0xFF000000));
            case "gradient" -> {
                List<Integer> colors = new ArrayList<>();
                for (String token : SourceHub.strings(source, "colors")) colors.add(color(token, 0xFF000000));
                if (colors.size() > 4) colors = colors.subList(0, 4);
                if (colors.isEmpty()) colors.add(0xFF000000);
                backdrop.gradient(colors, (float) SourceHub.number(source, "angle", 180));
            }
            case "sky" -> {
                refreshSky();
                minuteTicks.add(this::refreshSky);
            }
            default -> {
                backdrop.image(str(extra, "fit", bg == null ? "cover" : bg.fit() == null ? "cover" : bg.fit()), 0xFF000000);
                sources.observe(source.id(), (bitmap, title, credit) -> {
                    if (bitmap != null) backdrop.show(bitmap);
                });
            }
        }
        Integer tint = extra.containsKey("tint") ? color(str(extra, "tint", null), 0xFFFFFFFF) : null;
        List<Integer> duotone = new ArrayList<>();
        JsonElement duo = extra.get("duotone");
        if (duo != null && duo.isJsonArray()) {
            for (JsonElement c : (JsonArray) duo) if (c.isJsonPrimitive()) duotone.add(color(c.getAsString(), 0xFF000000));
        }
        backdrop.filters(tint, duotone, bool(extra, "grayscale"));
        double blur = num(extra, "blur", 0);
        if (blur > 0 && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            float r = (float) (blur * scale);
            backdrop.setRenderEffect(RenderEffect.createBlurEffect(r, r, Shader.TileMode.CLAMP));
        }
        MotionSpec.AmbientSpec ambient = motion.ambient;
        backdrop.ambient(ambient.type.equals("kenburns"), ambient.type.equals("drift"), ambient.speed, ambient.intensity);
        surface.addView(backdrop, matchParent());
        if (backdrop.animates()) ticker.add(backdrop);

        double scrimLevel = bg == null || bg.scrim() == null ? 0 : bg.scrim();
        scrim = new ScrimView(context, (float) scrimLevel, color(str(extra, "scrimColor", null), 0xFF000000),
                str(extra, "gradient", null), (float) num(extra, "vignette", 0));
        if (!scrim.empty()) {
            surface.addView(scrim, matchParent());
            if (ambient.type.equals("breathe")) {
                final ScrimView view = scrim;
                ticker.add(t -> view.setAlpha(1f - 0.3f * ambient.intensity
                        * (float) (0.5 + 0.5 * Math.sin(t * ambient.speed * 2 * Math.PI / 9))));
            }
        }

        int[] ambientColors = new int[ambient.colors.size()];
        for (int i = 0; i < ambientColors.length; i++) ambientColors[i] = color(ambient.colors.get(i), 0xFFFFFFFF);
        AmbientOverlay overlay = new AmbientOverlay(context, scale, ambient.speed);
        overlay.add(ambient.type, Math.max(0.15f, ambient.intensity), ambientColors);
        overlay.add(ambient.overlay, ambient.overlayIntensity, ambientColors);
        if (!overlay.empty()) {
            surface.addView(overlay, matchParent());
            ticker.add(overlay);
        }
    }

    /**
     * The optional shader background (docs/designs.md "Shader backgrounds"). It is a TextureView
     * above the declared background and below the scrim and native widget views; if GL cannot
     * start, it removes itself and the declared background stays visible. Rendering pauses with
     * the host and is released on detach.
     */
    /** Any visible app card that authors both transparency and a blur radius. */
    private boolean usesBackdropBlur() {
        for (String surfaceName : new String[]{"home", "screensaver"}) {
            for (WidgetNode node : doc.widgets(surfaceName)) {
                if (!node.visible()) continue;
                String type = node.typeName();
                if (!type.equals("dock") && !type.equals("applist")) continue;
                double opacity = propDouble(node, "bodyOpacity", 1);
                double blur = propDouble(node, "backdropBlur", 0);
                if (opacity < 1 && blur > 0) return true;
            }
        }
        return false;
    }

    private static double propDouble(WidgetNode node, String key, double fallback) {
        try {
            com.google.gson.JsonElement value = node.props().get(key);
            return value == null || !value.isJsonPrimitive() ? fallback : value.getAsDouble();
        } catch (RuntimeException ignored) {
            return fallback;
        }
    }

    @Override
    public BackdropBlur backdropBlur() {
        return backdropBlur;
    }

    private void buildShaderBackdrop() {
        ShaderConfig config = ShaderConfig.from(doc, context);
        if (config == null || !ShaderBackdrop.supported(context)) return;
        final ShaderBackdrop[] holder = new ShaderBackdrop[1];
        ShaderBackdrop view = new ShaderBackdrop(context, config, () -> {
            if (shaderBackdrop == holder[0]) shaderBackdrop = null;
            main.post(() -> {
                if (backdrop != null) backdrop.setVisibility(View.VISIBLE);
            });
            Log.i(TAG, "shader layer unavailable; keeping the design background");
        });
        // The opaque shader covers the declared background completely; drawing it underneath every
        // frame (gradients, vignette, image) is wasted work. It comes back if the shader fails.
        if (backdrop != null) backdrop.setVisibility(View.INVISIBLE);
        holder[0] = view;
        shaderBackdrop = view;
        surface.addView(view, Math.min(1, surface.getChildCount()), matchParent());
        view.pauseShader();
        if (ShaderConfig.ATMOS.equals(config.scene)) {
            minuteTicks.add(this::refreshAtmosphere);
            atmosObserver = new android.database.ContentObserver(main) {
                @Override
                public void onChange(boolean selfChange) {
                    // A look preview changes the whole Home: restart the widgets so the weather
                    // glyph and greeting follow the previewed sky (start() refreshes the sky too).
                    if (started) {
                        stop();
                        start();
                    } else {
                        refreshAtmosphere();
                    }
                }
            };
            try {
                context.getContentResolver().registerContentObserver(
                        Settings.Global.getUriFor(Atmosphere.WEATHER_SETTING), false, atmosObserver);
                context.getContentResolver().registerContentObserver(
                        Settings.Global.getUriFor(Atmosphere.DAYLIGHT_SETTING), false, atmosObserver);
            } catch (RuntimeException err) {
                atmosObserver = null;
            }
        }
    }

    private android.database.ContentObserver atmosObserver;
    private int atmosCode = -1;
    private double atmosWind = Double.NaN, atmosGust = Double.NaN;
    private long atmosFetched;

    /**
     * Live conditions for the atmos sky: real sun position every minute, current weather from the
     * same cached Open-Meteo request the weather widgets use (refetched at most every 15 minutes).
     */
    private void refreshAtmosphere() {
        ShaderBackdrop view = shaderBackdrop;
        if (view == null) return;
        Place p = place();
        double lat = p != null ? p.latitude : 40;
        double lon = p != null ? p.longitude
                : java.util.TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 3_600_000.0 * 15;
        long now = System.currentTimeMillis();
        view.atmosphere(Atmosphere.of(atmosCode, atmosWind, atmosGust, lat, lon, now, context.getContentResolver()));
        if (p == null || now - atmosFetched < 15 * 60_000L) return;
        atmosFetched = now;
        String url = WeatherData.url(p.latitude, p.longitude, p.units);
        String key = WeatherData.cacheKey(p.latitude, p.longitude, p.units);
        io().execute(() -> {
            String body = fetch(url, 30 * 60_000L, key);
            WeatherData data = body == null ? null : WeatherData.parse(body);
            if (data == null || !data.hasCurrent()) return;
            main.post(() -> {
                atmosCode = data.code;
                atmosWind = data.wind;
                atmosGust = data.gusts;
                refreshAtmosphere();
            });
        });
    }

    /** True while the real-time shader background is attached. */
    public boolean shaderActive() {
        return shaderBackdrop != null;
    }

    private void refreshSky() {
        Place p = place();
        double lat, lon;
        if (p != null) {
            lat = p.latitude;
            lon = p.longitude;
        } else {
            // No place: a mid-latitude sky at this time zone's longitude still follows the day.
            lat = 40;
            lon = java.util.TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 3_600_000.0 * 15;
        }
        backdrop.sky(Sky.palette(Sky.elevation(lat, lon, System.currentTimeMillis())));
    }

    private static FrameLayout.LayoutParams matchParent() {
        return new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
    }

    // ---- motion -------------------------------------------------------------------------------

    private void playEntrances() {
        List<int[]> rects = new ArrayList<>();
        for (Entry e : entries) rects.add(new int[]{e.node.rect().x(), e.node.rect().y()});
        List<Integer> order = MotionSpec.readingOrder(rects);
        MotionSpec.EntranceSpec spec = motion.entrance;
        for (int i = 0; i < order.size(); i++) {
            Entry e = entries.get(order.get(i));
            String type = e.motion.entrance != null ? e.motion.entrance : spec.type;
            long duration = e.motion.durationMs != null ? e.motion.durationMs : spec.durationMs;
            long delay = spec.delayMs + i * spec.staggerMs + e.motion.delayMs;
            entrance.play(e.slot, e.widget.view(), type, delay, duration, (e.style.shadow >>> 24) != 0);
        }
    }

    /** Widget loops (spin, float, pulse) and the {@code shapes} ambient, on each panel. */
    private void registerAmbientMotion() {
        MotionSpec.AmbientSpec ambient = motion.ambient;
        boolean shapes = ambient.type.equals("shapes");
        for (Entry e : entries) {
            String loop = e.motion.loop;
            boolean drifts = shapes && e.node.typeName().equals("shape");
            boolean loops = loop.equals("spin") || loop.equals("float") || loop.equals("pulse");
            if (!drifts && !loops) continue;
            ticker.add(t -> {
                float tx = 0, ty = 0, rotation = 0, s = 1;
                if (drifts) {
                    double k = t * ambient.speed;
                    float amp = 28f * scale * ambient.intensity;
                    tx = amp * (float) Math.sin(k * 0.21 + e.phase);
                    ty = amp * 0.8f * (float) Math.cos(k * 0.17 + e.phase * 1.3);
                    rotation = 6f * ambient.intensity * (float) Math.sin(k * 0.13 + e.phase);
                }
                switch (loop) {
                    case "spin" -> rotation += (float) ((t * 15) % 360);
                    case "float" -> ty += 10f * scale * (float) Math.sin(t * 2 * Math.PI / 6.5 + e.phase);
                    case "pulse" -> s = 1f + 0.035f * (float) (0.5 + 0.5 * Math.sin(t * 2 * Math.PI / 3.2 + e.phase));
                    default -> {
                    }
                }
                e.panel.setTranslationX(tx);
                e.panel.setTranslationY(ty);
                e.panel.setRotation(rotation);
                e.panel.setScaleX(s);
                e.panel.setScaleY(s);
            });
        }
    }

    // ---- focus --------------------------------------------------------------------------------

    private boolean focusable(Entry e) {
        return !screensaver && (e.card || e.node.focusable() || FOCUS_TYPES.contains(e.node.typeName()));
    }

    void onFocused(View focused) {
        if (focused != null && focused == restSink) return;
        // Only focus the person moved with the d-pad ticks; restores and refocusing stay silent.
        if (focused != null && android.os.SystemClock.uptimeMillis() - dpadAt < 300) sound("focus", entryOf(focused));
        if (focused != null && initialFocusDone) lastFocused = new WeakReference<>(focused);
        if (shaderBackdrop == null || focused == null || surface.getWidth() <= 0 || surface.getHeight() <= 0) return;
        int[] at = new int[2];
        int[] origin = new int[2];
        focused.getLocationOnScreen(at);
        surface.getLocationOnScreen(origin);
        float nx = (at[0] - origin[0] + focused.getWidth() * 0.5f) / surface.getWidth();
        float ny = (at[1] - origin[1] + focused.getHeight() * 0.5f) / surface.getHeight();
        shaderBackdrop.focus(Math.max(0f, Math.min(1f, nx)), Math.max(0f, Math.min(1f, ny)));
    }

    /** Holds focus while a {@code focus.rest} Home waits for its first key, so no tile shows focus. */
    private View restSink;

    private boolean resting() {
        return restSink != null && restSink.isFocused();
    }

    private void rest() {
        if (restSink == null || restSink.getParent() != surface) {
            restSink = new View(context);
            restSink.setFocusable(true);
            restSink.setFocusableInTouchMode(true);
            surface.addView(restSink, 0, new FrameLayout.LayoutParams(1, 1));
        }
        restSink.requestFocus();
    }

    /** First key on a resting Home: focus the tile left last, else the design's initial widget. */
    private void wake() {
        View last = lastFocused.get();
        if (last != null && last.isAttachedToWindow() && last.isShown() && isDescendant(surface, last) && last.requestFocus()) return;
        focusInitial();
    }

    private void restoreFocus() {
        if (!started) return;
        if (doc.focus().rest()) {
            rest();
            return;
        }
        if (!initialFocusDone) {
            focusInitial();
            return;
        }
        View last = lastFocused.get();
        if (last != null && last.isAttachedToWindow() && last.isShown() && isDescendant(surface, last)) {
            if (last.isFocused() || last.requestFocus()) return;
        }
        focusInitial();
    }

    private void focusInitial() {
        String initial = doc.focus().initial();
        Entry chosen = initial == null ? null : byId.get(initial);
        if (chosen == null || !focusable(chosen)) {
            chosen = null;
            for (Entry e : entries) {
                if (!focusable(e)) continue;
                if (e.node.typeName().equals("dock")) {
                    chosen = e;
                    break;
                }
                if (chosen == null) chosen = e;
            }
        }
        if (chosen == null) return;
        initialFocusDone = true;
        int[] at = new int[2];
        chosen.slot.getLocationOnScreen(at);
        if (!enter(chosen, at[0], at[1] + chosen.slot.getHeight() / 2f, View.FOCUS_DOWN)) {
            for (Entry e : entries) if (focusable(e) && e != chosen && enter(e, 0, 0, View.FOCUS_DOWN)) return;
        }
    }

    private boolean enter(Entry e, float x, float y, int direction) {
        try {
            if (e.widget.focusEntering(x, y)) return true;
        } catch (RuntimeException err) {
            Log.w(TAG, "widget " + e.node.id() + " could not take focus", err);
        }
        return e.slot.requestFocus(direction);
    }

    private long dpadAt;

    /** Every key on Home before any widget sees it: marks d-pad moves and sounds OK. */
    void keyArrived(KeyEvent event) {
        if (screensaver || doc == null || event.getAction() != KeyEvent.ACTION_DOWN) return;
        switch (event.getKeyCode()) {
            case KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.KEYCODE_DPAD_RIGHT, KeyEvent.KEYCODE_DPAD_UP,
                 KeyEvent.KEYCODE_DPAD_DOWN -> dpadAt = detail == null ? android.os.SystemClock.uptimeMillis() : 0;
            case KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER -> {
                okAt = event.getEventTime();
                if (event.getRepeatCount() == 0 && detail == null && !resting()) {
                    View focused = surface.findFocus();
                    Entry on = focused == null ? null : entryOf(focused);
                    if (on == null || !on.card || focused != on.slot || !UiSounds.get(context).suppressSelect(on.node.id())) sound("select", on);
                }
            }
            default -> {
            }
        }
    }

    /** D-pad routing between widgets (docs/designs.md "Focus"). */
    boolean routeKey(KeyEvent event) {
        if (screensaver || doc == null) return false;
        if (detail != null) {
            // An open window owns every key; Back plays the transition in reverse.
            if (radarDetail != null && radarDetail.handleKey(event)) return true;
            if (moonDetail != null && moonDetail.handleKey(event)) return true;
            if (calendarDetail != null && calendarDetail.handleKey(event)) return true;
            if (event.getKeyCode() == KeyEvent.KEYCODE_BACK && event.getAction() == KeyEvent.ACTION_UP) closeDetail();
            return event.getKeyCode() != KeyEvent.KEYCODE_HOME && event.getKeyCode() != KeyEvent.KEYCODE_POWER;
        }
        if (event.getAction() != KeyEvent.ACTION_DOWN) return false;
        if (resting()) {
            switch (event.getKeyCode()) {
                case KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.KEYCODE_DPAD_RIGHT, KeyEvent.KEYCODE_DPAD_UP,
                     KeyEvent.KEYCODE_DPAD_DOWN, KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER -> {
                    wake();
                    return true;
                }
                default -> {
                    return false;
                }
            }
        }
        if ((event.getKeyCode() == KeyEvent.KEYCODE_DPAD_CENTER || event.getKeyCode() == KeyEvent.KEYCODE_ENTER)
                && event.getRepeatCount() == 0) {
            View focused = surface.findFocus();
            Entry on = focused == null ? null : entryOf(focused);
            if (on != null && on.card && focused == on.slot) {
                openDetail(on);
                return true;
            }
            return false;
        }
        int direction;
        Dir dir;
        switch (event.getKeyCode()) {
            case KeyEvent.KEYCODE_DPAD_LEFT -> {
                direction = View.FOCUS_LEFT;
                dir = Dir.LEFT;
            }
            case KeyEvent.KEYCODE_DPAD_RIGHT -> {
                direction = View.FOCUS_RIGHT;
                dir = Dir.RIGHT;
            }
            case KeyEvent.KEYCODE_DPAD_UP -> {
                direction = View.FOCUS_UP;
                dir = Dir.UP;
            }
            case KeyEvent.KEYCODE_DPAD_DOWN -> {
                direction = View.FOCUS_DOWN;
                dir = Dir.DOWN;
            }
            default -> {
                return false;
            }
        }
        View focused = surface.findFocus();
        Entry from = focused == null ? null : entryOf(focused);
        if (from == null) {
            focusInitial();
            return true;
        }
        // Inside the widget first.
        View next = FocusFinder.getInstance().findNextFocus(from.slot, focused, direction);
        if (next != null && next != focused) {
            next.requestFocus(direction);
            return true;
        }
        // Scrolling lists lay out the next row only when asked through their own focus search.
        View searched = focused.focusSearch(direction);
        if (searched != null && searched != focused && isDescendant(from.slot, searched)) {
            searched.requestFocus(direction);
            return true;
        }
        Map<String, DeviceRect> rects = new LinkedHashMap<>();
        List<String> order = new ArrayList<>();
        for (Entry e : entries) {
            if (!focusable(e)) continue;
            rects.put(e.node.id(), e.rect);
            order.add(e.node.id());
        }
        Optional<Axis> axis = from.node.focusScope() ? Optional.ofNullable(from.node.axis()) : Optional.empty();
        Optional<String> target = FocusEngine.focusTarget(from.node.id(), dir, axis, rects, order, doc.focus().overrides());
        if (target.isEmpty() && axis.isPresent()) {
            // A scope at its edge along its own axis lets focus out to a widget card (a carousel's
            // first tile, LEFT, reaches Conditions), never to another scope.
            List<String> cards = new ArrayList<>();
            for (Entry e : entries) if (e.card && e != from) cards.add(e.node.id());
            target = FocusEngine.focusTarget(from.node.id(), dir, Optional.empty(), rects, cards, List.of());
        }
        if (target.isPresent()) {
            Entry to = byId.get(target.get());
            if (to != null && to != from && focusable(to)) {
                int[] at = new int[2];
                focused.getLocationOnScreen(at);
                enter(to, at[0] + focused.getWidth() / 2f, at[1] + focused.getHeight() / 2f, direction);
            }
        }
        // Never let Android's global search pick a widget on its own.
        return true;
    }

    // ---- detail windows -----------------------------------------------------------------------

    /** Opens {@code e}'s window with the design's transition (docs/designs.md "Detail windows"). */
    private void openDetail(Entry e) {
        if (detail != null || !(context instanceof Activity) || !(surface.getParent() instanceof ViewGroup)) return;
        Path outline = cardOutline(e);
        // The copies taken while the card was focused, else taken now, before anything new is drawn.
        DetailCapture capture = warm != null && warm.cardId.equals(e.node.id()) && warm.fresh() ? warm : null;
        boolean wasWarm = capture != null;
        if (capture == null) {
            releaseWarm();
            capture = takeCapture(e, outline);
        }
        warm = null;
        DetailSpec.Window w = detailSpec.window;
        DesignContext.Font numberFont = w.fontNum != null ? font(w.fontNum) : e.style.font;
        DesignContext.Font labelFont = w.font2 != null ? font(w.font2) : e.style.font2;
        DesignContext.Font titleFont = w.font != null ? font(w.font) : labelFont;
        int text = w.text != null ? color(w.text, e.style.color) : e.style.color;
        int muted = w.muted != null ? color(w.muted, e.style.muted) : e.style.muted;
        int accent = w.accent != null ? color(w.accent, e.style.accent) : e.style.accent;
        int panel = w.background != null ? color(w.background, 0xEE101418) : detailPanel(text);
        int border = w.border != null ? color(w.border, accent) : (accent & 0x00FFFFFF) | 0x55000000;
        int tagColor = w.tagColor != null ? color(w.tagColor, text) : text;
        int tagInk = w.tagInk != null ? color(w.tagInk, panel | 0xFF000000) : tokenColor("ink", panel | 0xFF000000);
        String flashName = detailSpec.transition.flash;
        int flash = flashName == null ? 0 : color(flashName, accent);
        DetailLook look = new DetailLook(titleFont, labelFont, numberFont, labelFont, text, muted, accent, panel, border,
                tagColor, tagInk, flash, scale);

        // Ticks a generic window's widget registers are removed with it.
        detailTicks = new ArrayList<>();
        detailTicks.addAll(minuteTicks);
        detailTicks.addAll(secondTicks);
        detailTicks.addAll(sessionMinuteTicks);
        detailTicks.addAll(sessionSecondTicks);
        detailTicks.addAll(frameTicks);
        View content;
        if (e.node.typeName().equals("radar")) {
            radarDetail = new com.gathin.tvhome.design.widgets.RadarDetail(this, look, e.style.prop("mode", "reflectivity"), e.style);
            content = radarDetail;
        } else if (DetailSpec.kind(e.node).equals("moon")) {
            moonDetail = new com.gathin.tvhome.design.widgets.MoonDetail(this, look, DetailSpec.sections(e.node));
            content = moonDetail;
        } else if (DetailSpec.kind(e.node).equals("calendar")) {
            calendarDetail = new com.gathin.tvhome.design.widgets.CalendarDetail(this, look, e.node,
                    DetailSpec.sections(e.node));
            content = calendarDetail;
        } else if (DetailSpec.kind(e.node).equals("weather")) {
            content = new com.gathin.tvhome.design.widgets.WeatherDetail(this, look, DetailSpec.sections(e.node));
        } else {
            detailWidget = Widgets.create(e.node, this);
            content = detailWidget == null ? new View(context) : new FitFrame(context, detailWidget.view(), e.rect.width(), e.rect.height());
        }
        detailEntry = e;
        detail = new DetailLayer((Activity) context, surface, detailSpec, look, DetailSpec.title(e.node), outline, content,
                shaderBackdrop == null, capture, wasWarm, okAt, this::detailClosed);
        detail.onBegin = () -> sound("open", e);
        ViewGroup parent = (ViewGroup) surface.getParent();
        parent.addView(detail, parent.indexOfChild(surface) + 1,
                new FrameLayout.LayoutParams(surface.getWidth(), surface.getHeight()));
        detail.setX(surface.getX());
        detail.setY(surface.getY());
        if (moonDetail != null || calendarDetail != null) {
            // These windows take focus so their own keys work; Back still closes through the host.
            detail.setDescendantFocusability(ViewGroup.FOCUS_AFTER_DESCENDANTS);
            if (moonDetail != null) moonDetail.requestFocus();
            else calendarDetail.requestFocus();
        }
        if (detailWidget != null) {
            try {
                if (started) detailWidget.start();
            } catch (RuntimeException err) {
                Log.w(TAG, "detail widget " + e.node.id() + " failed to start", err);
            }
        }
        // The card gives up focus so its border fades while it breaks; Back gives it back.
        rest();
        detail.open();
    }

    /**
     * The first of the design's glass, panel, surface, ground, bg or ink tokens that contrasts with the
     * window's text, else a dark or light glass, so a window is readable on every design.
     */
    private int detailPanel(int text) {
        boolean lightText = android.graphics.Color.luminance(text | 0xFF000000) > 0.4f;
        for (String token : new String[] {"glass", "panel", "surface", "ground", "bg", "ink"}) {
            int c = tokenColor(token, 0);
            if (c != 0 && (android.graphics.Color.luminance(c | 0xFF000000) > 0.4f) != lightText) return c;
        }
        return lightText ? 0xEE101418 : 0xF2F4F0E8;
    }

    /** UI sounds (docs/designs.md "UI sounds"); Home only. */
    private void sound(String event) {
        View focused = surface == null ? null : surface.findFocus();
        sound(event, focused == null ? null : entryOf(focused));
    }

    private void sound(String event, Entry entry) {
        if (!screensaver) UiSounds.get(context).play(event, entry == null ? null : entry.node.id());
    }

    /** A theme color token's value, or {@code fallback} when the design does not define it. */
    private int tokenColor(String token, int fallback) {
        String value = doc == null ? null : doc.theme().colors().get(token);
        return value == null ? fallback : Colors.resolve(value, null, fallback);
    }

    /** The card's outline in surface coordinates. */
    private Path cardOutline(Entry e) {
        Path outline = new Path();
        CardSlot.outlineOf(e.slot, outline);
        android.graphics.Matrix toSurface = new android.graphics.Matrix();
        FocusMotion.hostMatrix(e.slot, surface, toSurface);
        outline.transform(toSurface);
        return outline;
    }

    private DetailCapture takeCapture(Entry e, Path outline) {
        DetailSpec.Transition t = detailSpec.transition;
        boolean moving = !t.type.equals("none");
        android.graphics.RectF bounds = new android.graphics.RectF();
        outline.computeBounds(bounds, true);
        return DetailCapture.take((Activity) context, surface, e.node.id(), bounds, scale, moving ? t.blur : 0f,
                moving && (t.type.equals("shatter") || t.type.equals("dissolve")));
    }

    /** Copies for the focused card, taken once its focus look has settled: OK then starts at once. */
    private DetailCapture warm;
    private View warmSlot;
    private long okAt;
    private final Runnable warmTask = this::warmNow;

    private void warmNow() {
        Entry e = warmSlot == null ? null : entryOf(warmSlot);
        if (e == null || !e.slot.isFocused() || detail != null || !started || screensaver
                || !(context instanceof Activity)) return;
        releaseWarm();
        warm = takeCapture(e, cardOutline(e));
        // Kept fresh while the card stays focused.
        surface.postDelayed(warmTask, 45_000);
    }

    private void cardFocused(View slot, boolean has) {
        surface.removeCallbacks(warmTask);
        if (has) {
            warmSlot = slot;
            surface.postDelayed(warmTask, 200);
        } else if (detail == null) {
            releaseWarm();
        }
    }

    private void releaseWarm() {
        if (warm != null) warm.release();
        warm = null;
    }

    private void closeDetail() {
        if (detail != null && !detail.closing()) sound("close", detailEntry);
        if (detail != null) detail.close(null);
    }

    private void dismissDetail() {
        if (detail != null) detail.dismiss();
    }

    private void detailClosed() {
        Entry e = detailEntry;
        if (detailWidget != null) {
            try {
                detailWidget.stop();
            } catch (RuntimeException err) {
                Log.w(TAG, "detail widget failed to stop", err);
            }
        }
        if (detailTicks != null) {
            minuteTicks.retainAll(detailTicks);
            secondTicks.retainAll(detailTicks);
            sessionMinuteTicks.retainAll(detailTicks);
            sessionSecondTicks.retainAll(detailTicks);
            frameTicks.retainAll(detailTicks);
        }
        View body = detail == null ? null : detail.body();
        if (body instanceof ViewGroup) {
            View content = ((ViewGroup) body).getChildCount() > 0 ? ((ViewGroup) body).getChildAt(0) : null;
            if (content instanceof com.gathin.tvhome.design.widgets.WeatherDetail) {
                ((com.gathin.tvhome.design.widgets.WeatherDetail) content).release();
            }
        }
        if (radarDetail != null) radarDetail.release();
        radarDetail = null;
        if (moonDetail != null) moonDetail.release();
        moonDetail = null;
        if (calendarDetail != null) calendarDetail.release();
        calendarDetail = null;
        detailWidget = null;
        detailTicks = null;
        detail = null;
        detailEntry = null;
        if (started && e != null && e.slot.isAttachedToWindow()) e.slot.requestFocus();
    }

    /** A nested detail owns Back, including gesture/dispatcher Back delivered to the Activity. */
    public boolean handleBack() {
        if (detail == null) return false;
        closeDetail();
        return true;
    }

    /** True while a detail window is open (for tests and the companion). */
    public boolean detailOpen() {
        return detail != null;
    }

    /** A widget drawn at its own size, scaled to fit and centered in a detail window. */
    private static final class FitFrame extends FrameLayout {
        private final View child;
        private final int cw, ch;

        FitFrame(Context context, View child, int cw, int ch) {
            super(context);
            this.child = child;
            this.cw = Math.max(1, cw);
            this.ch = Math.max(1, ch);
            setClipChildren(false);
            if (child.getParent() instanceof ViewGroup) ((ViewGroup) child.getParent()).removeView(child);
            addView(child, new FrameLayout.LayoutParams(this.cw, this.ch));
        }

        @Override
        protected void onLayout(boolean changed, int l, int t, int r, int b) {
            super.onLayout(changed, l, t, r, b);
            float s = Math.min((r - l) / (float) cw, (b - t) / (float) ch);
            child.setPivotX(0);
            child.setPivotY(0);
            child.setScaleX(s);
            child.setScaleY(s);
            child.setTranslationX(((r - l) - cw * s) / 2f);
            child.setTranslationY(((b - t) - ch * s) / 2f);
        }
    }

    private Entry entryOf(View view) {
        for (Entry e : entries) if (isDescendant(e.slot, view)) return e;
        return null;
    }

    private static boolean isDescendant(View ancestor, View view) {
        View v = view;
        while (v != null) {
            if (v == ancestor) return true;
            v = v.getParent() instanceof View ? (View) v.getParent() : null;
        }
        return false;
    }

    private void whenLaidOut(Runnable action) {
        if (surface.isLaidOut() && !surface.isLayoutRequested()) {
            main.post(action);
            return;
        }
        surface.getViewTreeObserver().addOnGlobalLayoutListener(new ViewTreeObserver.OnGlobalLayoutListener() {
            @Override
            public void onGlobalLayout() {
                surface.getViewTreeObserver().removeOnGlobalLayoutListener(this);
                if (started) action.run();
            }
        });
    }

    // ---- ticks --------------------------------------------------------------------------------

    private void scheduleMinute() {
        long now = System.currentTimeMillis();
        main.removeCallbacks(minuteRunner);
        main.postDelayed(minuteRunner, 60_000L - now % 60_000L + 20);
    }

    private void scheduleSecond() {
        long now = System.currentTimeMillis();
        main.removeCallbacks(secondRunner);
        main.postDelayed(secondRunner, 1_000L - now % 1_000L + 5);
    }

    @SafeVarargs
    private final void runAll(Set<Runnable>... sets) {
        for (Set<Runnable> set : sets) {
            for (Runnable tick : new ArrayList<>(set)) {
                try {
                    tick.run();
                } catch (RuntimeException err) {
                    Log.w(TAG, "tick failed", err);
                }
            }
        }
    }

    // ---- DesignContext ------------------------------------------------------------------------

    @Override
    public Context android() {
        return context;
    }

    @Override
    public String globalSetting(String key, int maxChars) {
        try {
            String value = Settings.Global.getString(context.getContentResolver(), key);
            return value != null && value.length() <= maxChars ? value : null;
        } catch (RuntimeException error) {
            return null;
        }
    }

    @Override
    public ThemeDocument document() {
        return doc;
    }

    @Override
    public boolean screensaver() {
        return screensaver;
    }

    @Override
    public float scale() {
        return scale;
    }

    @Override
    public Font font(String token) {
        String key = token == null ? "body" : token;
        Font cached = fonts.get(key);
        if (cached != null) return cached;
        FontSpec spec = doc.theme().fonts().get(key);
        if (spec == null) spec = doc.theme().fonts().get("body");
        Font font;
        if (spec == null) {
            font = new Font(Fonts.typeface(context, "Outfit", 400, false, null), px(32), 0f, 1.15f, "none");
        } else {
            Map<String, JsonElement> f = spec.extra();
            Map<String, Double> axes = new HashMap<>();
            JsonElement rawAxes = f.get("axes");
            if (rawAxes != null && rawAxes.isJsonObject()) {
                for (Map.Entry<String, JsonElement> a : ((JsonObject) rawAxes).entrySet()) {
                    if (a.getValue().isJsonPrimitive() && a.getValue().getAsJsonPrimitive().isNumber()) {
                        axes.put(a.getKey(), a.getValue().getAsDouble());
                    }
                }
            }
            int weight = (int) Math.round(num(f, "weight", 400));
            font = new Font(Fonts.typeface(context, spec.family(), weight, bool(f, "italic"), axes),
                    px(Math.max(1, num(f, "size", 32))), (float) num(f, "tracking", 0),
                    (float) Math.max(0.5, num(f, "lineHeight", 1.15)), str(f, "case", "none"));
        }
        fonts.put(key, font);
        return font;
    }

    @Override
    public int color(String tokenOrLiteral, int fallback) {
        return Colors.resolve(tokenOrLiteral, doc == null ? null : doc.theme().colors(), fallback);
    }

    @Override
    public Place place() {
        if (placeRead) return place;
        placeRead = true;
        place = readPlace();
        if (place != null) {
            String units = TvOptions.units(context, place.units);
            if (!units.equals(place.units)) place = new Place(place.latitude, place.longitude, place.name, units);
        }
        return place;
    }

    private Place readPlace() {
        JsonElement location = doc.extra().get("location");
        if (location != null && location.isJsonObject()) {
            Map<String, JsonElement> l = new HashMap<>();
            ((JsonObject) location).entrySet().forEach(e -> l.put(e.getKey(), e.getValue()));
            double lat = num(l, "latitude", Double.NaN), lon = num(l, "longitude", Double.NaN);
            if (validPlace(lat, lon)) {
                return new Place(lat, lon, str(l, "place", ""), units(str(l, "units", null)));
            }
        }
        try {
            HomeLayout layout = HomeLayout.decode(
                    Settings.Global.getString(context.getContentResolver(), HomeLayout.SETTING));
            if (layout != null && layout.weather != null && layout.weather.enabled) {
                return new Place(layout.weather.latitude, layout.weather.longitude, layout.weather.place,
                        units(layout.weather.units));
            }
        } catch (RuntimeException ignored) {
        }
        // Compiled weather settings, when the person configured them in config.xml.
        try {
            if (context.getResources().getBoolean(R.bool.show_weather)) {
                double lat = Double.parseDouble(context.getString(R.string.weather_latitude).trim());
                double lon = Double.parseDouble(context.getString(R.string.weather_longitude).trim());
                if (validPlace(lat, lon)) {
                    return new Place(lat, lon, context.getString(R.string.weather_place),
                            units(context.getString(R.string.weather_units)));
                }
            }
        } catch (RuntimeException ignored) {
        }
        // No silent default city. Built-in designs follow the person's chosen weather
        // location; a widget may opt in to its own props.location override. Without either,
        // weather-dependent widgets hide rather than invent a place from the time zone.
        return null;
    }

    private static boolean validPlace(double lat, double lon) {
        return Double.isFinite(lat) && Double.isFinite(lon) && lat >= -90 && lat <= 90 && lon >= -180 && lon <= 180;
    }

    private static String units(String value) {
        if ("celsius".equals(value) || "fahrenheit".equals(value)) return value;
        return Locale.getDefault().getCountry().equals("US") ? "fahrenheit" : "celsius";
    }

    @Override
    public Executor io() {
        return io;
    }

    @Override
    public Handler main() {
        return main;
    }

    @Override
    public String fetch(String url, long maxAgeMs, String cacheKey) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            Log.e(TAG, "fetch() on the main thread ignored: " + url);
            return null;
        }
        return DesignNet.get(context).fetch(url, maxAgeMs, cacheKey);
    }

    @Override
    public Bitmap fetchBitmap(String url, int maxWidthPx, String cacheKey) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            Log.e(TAG, "fetchBitmap() on the main thread ignored: " + url);
            return null;
        }
        return DesignNet.get(context).fetchBitmap(url, maxWidthPx, cacheKey);
    }

    @Override
    public byte[] fetchBytes(String url, long maxAgeMs, int maxBytes, String cacheKey) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            Log.e(TAG, "fetchBytes() on the main thread ignored: " + url);
            return null;
        }
        return DesignNet.get(context).fetchBytes(url, maxAgeMs, maxBytes, cacheKey);
    }

    @Override
    public void observeSource(String sourceId, SourceListener listener) {
        if (sources != null) sources.observe(sourceId, listener);
    }

    @Override
    public List<App> dockApps(List<String> packages) {
        return apps.dock(packages);
    }

    @Override
    public List<App> allApps() {
        return apps.all();
    }

    private LaunchStinger stinger;

    @Override
    public void launch(App app) {
        if (screensaver || app == null) return;
        sound("launch");
        MotionSpec.LaunchSpec spec = motion.launch;
        View tile = surface.findFocus();
        if (spec.type.equals("none") || animatorScale() <= 0f || tile == null) {
            apps.launch(app);
            return;
        }
        if (stinger == null) {
            int light = color(spec.color == null ? "accent" : spec.color, 0xFFFFFFFF);
            android.graphics.drawable.Drawable mark = spec.mark
                    ? context.getDrawable(com.gathin.tvhome.R.drawable.brand_mark) : null;
            stinger = new LaunchStinger(surface, spec, light, 0xFF0A0806, mark);
        }
        int[] at = new int[2], origin = new int[2];
        tile.getLocationInWindow(at);
        surface.getLocationInWindow(origin);
        float left = at[0] - origin[0], top = at[1] - origin[1];
        android.graphics.RectF from = new android.graphics.RectF(left, top,
                left + tile.getWidth() * tile.getScaleX(), top + tile.getHeight() * tile.getScaleY());
        stinger.play(from, tile, () -> apps.launch(app));
    }

    @Override
    public void openSystem(String item) {
        if (screensaver || item == null) return;
        switch (item) {
            case "inputs" -> {
                View anchor = surface.findFocus();
                if (context instanceof Activity) {
                    SystemActions.showInputs((Activity) context, anchor != null ? anchor : surface);
                }
            }
            case "network" -> SystemActions.openWifi(context);
            case "settings" -> SystemActions.openSettings(context);
            case "search" -> com.gathin.tvhome.panel.PanelActivity.open(context);
            default -> {
            }
        }
    }

    @Override
    public String networkLabel() {
        return SystemActions.networkLabel(context);
    }

    @Override
    public void attachFocus(View tile, int ink, int fill) {
        if (screensaver || tile == null || focusMotion == null) return;
        focusMotion.attach(tile, ink, fill);
    }

    @Override
    public void onMinute(Runnable tick) {
        if (tick == null) return;
        if (started && !starting) {
            sessionMinuteTicks.add(tick);
            main.post(() -> {
                if (started) tick.run();
            });
        } else if (started) {
            sessionMinuteTicks.add(tick);
        } else {
            minuteTicks.add(tick);
        }
    }

    @Override
    public void cancelTicks(Runnable tick) {
        minuteTicks.remove(tick);
        sessionMinuteTicks.remove(tick);
        secondTicks.remove(tick);
        sessionSecondTicks.remove(tick);
    }

    @Override
    public String lastForegroundPackage() {
        return DesignApps.lastLaunched();
    }

    @Override
    public void onFrame(int fps, Runnable tick) {
        if (tick == null || !started || fps <= 0) return;
        // The nearest rate that divides 60, so lower rates land on a subset of the higher ones' frames.
        int every = Math.max(1, Math.round(60f / Math.min(60, fps)));
        while (60 % every != 0) every++;
        frameTicks.add(new FrameTick(every, tick));
        if (!frameClockRunning) {
            frameClockRunning = true;
            android.view.Choreographer.getInstance().postFrameCallback(frameClock);
        }
    }

    @Override
    public void onSecond(Runnable tick) {
        if (tick == null) return;
        if (started) {
            sessionSecondTicks.add(tick);
            if (!starting) scheduleSecond();
        } else {
            secondTicks.add(tick);
        }
    }

    // ---- json ---------------------------------------------------------------------------------

    private static String str(Map<String, JsonElement> m, String key, String fallback) {
        JsonElement v = m.get(key);
        return v != null && v.isJsonPrimitive() ? v.getAsString() : fallback;
    }

    private static double num(Map<String, JsonElement> m, String key, double fallback) {
        JsonElement v = m.get(key);
        if (v == null || !v.isJsonPrimitive() || !v.getAsJsonPrimitive().isNumber()) return fallback;
        double d = v.getAsDouble();
        return Double.isFinite(d) ? d : fallback;
    }

    private static boolean bool(Map<String, JsonElement> m, String key) {
        JsonElement v = m.get(key);
        return v != null && v.isJsonPrimitive() && v.getAsJsonPrimitive().isBoolean() && v.getAsBoolean();
    }
}
