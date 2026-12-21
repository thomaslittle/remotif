package com.gathin.tvhome.design.widgets;

import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RadialGradient;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.Typeface;
import android.view.KeyEvent;
import android.view.View;

import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DetailLook;

import java.text.NumberFormat;
import java.time.Instant;
import java.time.LocalDateTime;
import java.time.ZoneId;
import java.time.ZoneOffset;
import java.time.format.DateTimeFormatter;
import java.time.format.TextStyle;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * The {@code moon} detail window (docs/designs.md "Detail windows"): the NASA SVS Dial-A-Moon
 * frame image with the model's own measurements, grouped as phase and illumination, orbit
 * (distance, age, apparent diameter) and orientation (libration, bright limb, J2000 position),
 * then the source and frame time. Sections and their order come from {@code detail.sections};
 * only values the model actually reported are shown. When the model is unavailable the bundled
 * near-side artwork with the locally computed phase is labeled as the fallback. Everything is
 * drawn from the design's fonts and colors; the window scrolls with Up/Down and Page Up/Page Down
 * when the viewport is shorter than the content.
 */
public final class MoonDetail extends View {
    /** Natural height of each section, in canvas units. */
    private static final float OVERVIEW_H = 296, ORBIT_H = 84, ORIENTATION_H = 128, SOURCE_H = 44, GAP = 24;

    private final DesignContext ctx;
    private final DetailLook look;
    private final List<String> sections;
    private final boolean clock24, south;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint imagePaint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
    private final Paint line = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path shape = new Path(), lit = new Path();
    private final RectF dst = new RectF();
    private Bitmap artwork;

    private NasaMoon.Frame frame;
    private Astro.MoonPhase local;
    private volatile boolean released;
    private float contentPx, scrollY;

    private String phaseName = "", illumination = "—", state = "";
    private String frameTime = "", localTime = "";
    private boolean fallback;
    private final List<Metric> orbit = new ArrayList<>(), orientation = new ArrayList<>();

    private static final class Metric {
        final String label, value;

        Metric(String label, String value) {
            this.label = label;
            this.value = value;
        }
    }

    public MoonDetail(DesignContext ctx, DetailLook look, List<String> sections) {
        super(ctx.android());
        this.ctx = ctx;
        this.look = look;
        this.sections = sections;
        this.clock24 = ClockText.is24(ctx.clockFormat());
        DesignContext.Place place = ctx.place();
        this.south = place != null && place.latitude < 0;
        this.local = Astro.moon(System.currentTimeMillis());
        line.setStyle(Paint.Style.STROKE);
        line.setStrokeCap(Paint.Cap.ROUND);
        line.setStrokeJoin(Paint.Join.ROUND);
        setFocusable(true);
        setFocusableInTouchMode(true);
        load();
    }

    /** Warms the hourly frame when a moon card gains focus, so opening it finds its data at once. */
    public static void prefetch(DesignContext ctx) {
        ctx.io().execute(() -> NasaMoon.get(ctx.android(), System.currentTimeMillis()));
    }

    private void load() {
        ctx.io().execute(() -> {
            NasaMoon.Frame next;
            try {
                next = NasaMoon.get(ctx.android(), System.currentTimeMillis());
            } catch (RuntimeException e) {
                next = NasaMoon.fallback(Math.floorDiv(System.currentTimeMillis(), 3_600_000L) * 3_600_000L,
                        System.currentTimeMillis());
            }
            NasaMoon.Frame result = next;
            Bitmap art = Artwork.builtin(ctx.android(), Artwork.LUNAR_NEARSIDE);
            ctx.main().post(() -> {
                if (released) return;
                artwork = art;
                apply(result);
                invalidate();
            });
        });
    }

    /** Stops a late response when the window goes away. */
    public void release() {
        released = true;
    }

    private void apply(NasaMoon.Frame f) {
        frame = f;
        long time = f.time > 0 ? f.time : System.currentTimeMillis();
        local = Astro.moon(time);
        phaseName = local.name;
        fallback = f.image == null;
        boolean hasPhase = Double.isFinite(f.phase());
        illumination = hasPhase ? Math.round(f.phase()) + "%"
                : fallback ? local.percent() + "%" : "—";
        orbit.clear();
        if (Double.isFinite(f.distance())) {
            orbit.add(new Metric("Earth distance", grouped(f.distance()) + " km"));
        }
        if (Double.isFinite(f.age())) {
            orbit.add(new Metric("Lunar age", String.format(Locale.getDefault(), "%.1f days", f.age())));
        }
        if (Double.isFinite(f.diameter())) {
            orbit.add(new Metric("Angular diameter", grouped(f.diameter()) + "″ · "
                    + String.format(Locale.getDefault(), "%.1f′", f.diameter() / 60.0)));
        }
        orientation.clear();
        if (Double.isFinite(f.subearthLon())) orientation.add(new Metric("Sub-Earth longitude", degrees(f.subearthLon())));
        if (Double.isFinite(f.subearthLat())) orientation.add(new Metric("Sub-Earth latitude", degrees(f.subearthLat())));
        if (Double.isFinite(f.subsolarLon())) orientation.add(new Metric("Subsolar longitude", degrees(f.subsolarLon())));
        if (Double.isFinite(f.subsolarLat())) orientation.add(new Metric("Subsolar latitude", degrees(f.subsolarLat())));
        if (Double.isFinite(f.posAngle())) orientation.add(new Metric("Bright-limb angle", String.format(Locale.getDefault(), "%.1f°", f.posAngle())));
        if (Double.isFinite(f.ra())) orientation.add(new Metric("Right ascension", ra(f.ra())));
        if (Double.isFinite(f.dec())) orientation.add(new Metric("Declination", degrees(f.dec())));
        state = f.state;
        frameTime = DateTimeFormatter.ofPattern("d MMM yyyy, HH:mm 'UTC'", Locale.getDefault())
                .format(Instant.ofEpochMilli(time).atZone(ZoneOffset.UTC));
        ZoneId zone = ZoneId.systemDefault();
        LocalDateTime at = LocalDateTime.ofInstant(Instant.ofEpochMilli(time), zone);
        String clock = ClockText.time(at.toLocalTime(), clock24);
        if (!clock24) clock += " " + ClockText.meridiem(at.toLocalTime(), Locale.getDefault());
        localTime = clock + " " + zone.getDisplayName(TextStyle.SHORT, Locale.getDefault());
    }

    // ---- keys and scrolling -------------------------------------------------------------------

    /** Up/Down scroll by a row, Page Up/Page Down by a screen. Back belongs to the host. */
    public boolean handleKey(KeyEvent e) {
        if (e.getAction() != KeyEvent.ACTION_DOWN || contentPx <= 0) return false;
        float max = Math.max(0, contentPx - getHeight());
        if (max <= 0) return false;
        float step = 84 * look.unit, page = Math.max(step, getHeight() * 0.8f);
        float next = scrollY;
        switch (e.getKeyCode()) {
            case KeyEvent.KEYCODE_DPAD_UP -> next -= step;
            case KeyEvent.KEYCODE_DPAD_DOWN -> next += step;
            case KeyEvent.KEYCODE_PAGE_UP, KeyEvent.KEYCODE_CHANNEL_UP -> next -= page;
            case KeyEvent.KEYCODE_PAGE_DOWN, KeyEvent.KEYCODE_CHANNEL_DOWN -> next += page;
            default -> {
                return false;
            }
        }
        next = Math.max(0, Math.min(max, next));
        if (next == scrollY) return false;
        scrollY = next;
        invalidate();
        return true;
    }

    @Override
    public boolean onKeyDown(int keyCode, KeyEvent event) {
        return handleKey(event) || super.onKeyDown(keyCode, event);
    }

    @Override
    protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        requestFocus();
    }

    @Override
    protected void onSizeChanged(int w, int h, int oldw, int oldh) {
        super.onSizeChanged(w, h, oldw, oldh);
        scrollY = Math.max(0, Math.min(scrollY, Math.max(0, contentPx - h)));
    }

    // ---- drawing ------------------------------------------------------------------------------

    @Override
    protected void onDraw(Canvas c) {
        float u = look.unit, w = getWidth(), h = getHeight();
        if (frame == null) {
            text(c, "Loading the NASA moon model…", look.label, look.muted, 26 * u, 0, h * 0.5f, Paint.Align.LEFT);
            return;
        }
        List<String> blocks = new ArrayList<>();
        float total = 0;
        for (String s : sections) {
            float bh = height(s);
            if (bh <= 0) continue;
            blocks.add(s);
            total += bh * u;
        }
        if (!blocks.isEmpty()) total += GAP * u * (blocks.size() - 1);
        contentPx = total;
        float max = Math.max(0, total - h);
        scrollY = Math.max(0, Math.min(scrollY, max));

        c.save();
        c.clipRect(0, 0, w, h);
        c.translate(0, -scrollY);
        float y = 0;
        for (String s : blocks) {
            float bh = height(s) * u;
            switch (s) {
                case "overview" -> drawOverview(c, y, w, bh, u);
                case "orbit" -> drawOrbit(c, y, w, bh, u);
                case "orientation" -> drawOrientation(c, y, w, bh, u);
                case "source" -> drawSource(c, y, w, bh, u);
                default -> {
                }
            }
            y += bh + GAP * u;
        }
        c.restore();
        if (total > h) drawScrollbar(c, w, h, total, u);
    }

    /** Natural height of one section, in canvas units; 0 hides a section with no validated data. */
    private float height(String section) {
        return switch (section) {
            case "overview" -> OVERVIEW_H;
            case "orbit" -> orbit.isEmpty() ? 0 : ORBIT_H;
            case "orientation" -> orientation.isEmpty() ? 0 : ORIENTATION_H;
            case "source" -> SOURCE_H;
            default -> 0;
        };
    }

    private void drawOverview(Canvas c, float y, float w, float h, float u) {
        float caption = fallback ? 24 * u : 0;
        float disc = Math.min(280 * u, Math.min(w * 0.44f, h - caption));
        float r = disc / 2f, cx = r, cy = (h - caption) / 2f;
        drawMoon(c, cx, cy, r, u);
        if (fallback) {
            float size = fitSize("Bundled near-side · local phase", look.label, 15 * u, disc);
            text(c, "Bundled near-side · local phase", look.label, look.muted, size, cx, h - 4 * u, Paint.Align.CENTER);
        }
        float x = disc + 36 * u, cw = Math.max(60 * u, w - x);
        text(c, "PHASE", look.label, look.muted, 17 * u, x, y + 24 * u, Paint.Align.LEFT);
        text(c, phaseName, look.title, look.text,
                fitSize(phaseName, look.title, 42 * u, cw), x, y + 72 * u, Paint.Align.LEFT);
        // A slanted accent rule, like the design's own card details.
        shape.rewind();
        shape.moveTo(x, y + 86 * u);
        shape.lineTo(x + Math.min(120 * u, cw * 0.4f), y + 86 * u);
        shape.lineTo(x + Math.min(120 * u, cw * 0.4f) + 7 * u, y + 92 * u);
        shape.lineTo(x + 7 * u, y + 92 * u);
        shape.close();
        fill.setColor(withAlpha(look.accent, 210));
        c.drawPath(shape, fill);

        float size = fitSize(illumination, look.number, 108 * u, cw);
        text(c, illumination, look.number, look.text, size, x, y + 204 * u, Paint.Align.LEFT);
        text(c, "ILLUMINATED", look.label, look.muted, 18 * u, x, y + 236 * u, Paint.Align.LEFT);
        if (!fallback && Double.isFinite(frame.obscuration()) && frame.obscuration() >= 0.5) {
            text(c, String.format(Locale.getDefault(), "%.1f%% obscured", frame.obscuration()),
                    look.label, look.muted, 17 * u, x, y + 264 * u, Paint.Align.LEFT);
        }
    }

    private void drawMoon(Canvas c, float cx, float cy, float r, float u) {
        // A faint glow separates the image from the window glass without adding a second mask.
        paint.setShader(new RadialGradient(cx, cy, r * 1.22f,
                new int[] {withAlpha(look.accent, 42), withAlpha(look.accent, 0)},
                new float[] {0.62f, 1f}, Shader.TileMode.CLAMP));
        c.drawCircle(cx, cy, r * 1.22f, paint);
        paint.setShader(null);
        dst.set(cx - r, cy - r, cx + r, cy + r);
        if (!fallback && frame.image != null) {
            shape.rewind();
            shape.addCircle(cx, cy, r, Path.Direction.CW);
            c.save();
            c.clipPath(shape);
            if (south) c.rotate(180, cx, cy);
            c.drawBitmap(frame.image, null, dst, imagePaint);
            c.restore();
        } else {
            fill.setColor(withAlpha(look.text, 26));
            c.drawCircle(cx, cy, r, fill);
            buildLit(cx, cy, r);
            c.save();
            c.clipPath(lit);
            if (artwork != null) {
                if (south) c.rotate(180, cx, cy);
                c.drawBitmap(artwork, null, dst, imagePaint);
            } else {
                fill.setColor(withAlpha(look.text, 150));
                c.drawPath(lit, fill);
            }
            c.restore();
        }
        line.setColor(withAlpha(look.accent, 120));
        line.setStrokeWidth(Math.max(1f, 1.5f * u));
        c.drawCircle(cx, cy, r - line.getStrokeWidth() / 2f, line);
    }

    /** Lit region for the bundled near-side artwork, matched to the hemisphere. */
    private void buildLit(float cx, float cy, float r) {
        double k = local.illumination;
        float side = (local.waxing ^ south) ? 1f : -1f;
        lit.rewind();
        int steps = 48;
        for (int i = 0; i <= steps; i++) {
            double a = -Math.PI / 2 + Math.PI * i / steps;
            float px = (float) (Math.cos(a) * r) * side, py = (float) (Math.sin(a) * r);
            if (i == 0) lit.moveTo(cx + px, cy + py);
            else lit.lineTo(cx + px, cy + py);
        }
        for (int i = 0; i <= steps; i++) {
            double a = Math.PI / 2 - Math.PI * i / steps;
            float px = (float) ((1 - 2 * k) * Math.cos(a) * r) * side, py = (float) (Math.sin(a) * r);
            lit.lineTo(cx + px, cy + py);
        }
        lit.close();
    }

    private void drawOrbit(Canvas c, float y, float w, float h, float u) {
        heading(c, "ORBIT", y + 18 * u, u);
        int n = orbit.size();
        if (n == 0) return;
        float cw = w / n;
        for (int i = 0; i < n; i++) {
            Metric m = orbit.get(i);
            float x = cw * i;
            if (i > 0) divider(c, x, y + 26 * u, y + h - 4 * u, u);
            text(c, m.label, look.label, look.muted, 16 * u, x + 14 * u, y + 48 * u, Paint.Align.LEFT);
            text(c, m.value, look.number, look.text,
                    fitSize(m.value, look.number, 30 * u, cw - 24 * u), x + 14 * u, y + 76 * u, Paint.Align.LEFT);
        }
    }

    private void drawOrientation(Canvas c, float y, float w, float h, float u) {
        heading(c, "LIBRATION & ORIENTATION", y + 18 * u, u);
        int n = orientation.size();
        if (n == 0) return;
        int columns = Math.min(4, n);
        float cw = w / columns;
        for (int i = 0; i < n; i++) {
            Metric m = orientation.get(i);
            int row = i / columns, col = i % columns;
            float x = cw * col, top = y + 34 * u + row * 50 * u;
            if (col > 0) divider(c, x, top, top + 44 * u, u);
            text(c, m.label, look.label, look.muted, 16 * u, x + 12 * u, top + 16 * u, Paint.Align.LEFT);
            text(c, m.value, look.number, look.text,
                    fitSize(m.value, look.number, 26 * u, cw - 20 * u), x + 12 * u, top + 40 * u, Paint.Align.LEFT);
        }
    }

    private void drawSource(Canvas c, float y, float w, float h, float u) {
        text(c, "NASA SVS Dial-A-Moon model", look.label, look.muted, 16 * u, 0, y + 16 * u, Paint.Align.LEFT);
        String times = frameTime + " · " + localTime + " · ";
        float stateSize = 16 * u, stateW = width(state, look.label, stateSize);
        float size = fitSize(times, look.label, 16 * u, Math.max(40 * u, w - stateW));
        text(c, times, look.label, look.muted, size, 0, y + 38 * u, Paint.Align.LEFT);
        int color = "stale".equals(state) || "fallback".equals(state) ? look.accent : look.muted;
        text(c, state, look.label, color, stateSize, width(times, look.label, size), y + 38 * u, Paint.Align.LEFT);
    }

    private void heading(Canvas c, String label, float baseline, float u) {
        shape.rewind();
        float bw = Math.min(26 * u, 18 * u + label.length() * u);
        shape.moveTo(0, baseline - 10 * u);
        shape.lineTo(bw, baseline - 10 * u);
        shape.lineTo(bw + 5 * u, baseline - 4 * u);
        shape.lineTo(5 * u, baseline - 4 * u);
        shape.close();
        fill.setColor(withAlpha(look.accent, 210));
        c.drawPath(shape, fill);
        text(c, label, look.label, look.muted, 16 * u, bw + 14 * u, baseline, Paint.Align.LEFT);
    }

    private void divider(Canvas c, float x, float top, float bottom, float u) {
        line.setColor(withAlpha(look.muted, 45));
        line.setStrokeWidth(Math.max(1f, u));
        c.drawLine(x, top, x - 4 * u, bottom, line);
    }

    private void drawScrollbar(Canvas c, float w, float h, float total, float u) {
        float track = h - 10 * u, thumb = Math.max(36 * u, track * h / total);
        float travel = track - thumb;
        float at = travel * (scrollY / Math.max(1f, total - h));
        float x = w - 5 * u;
        fill.setColor(withAlpha(look.muted, 38));
        c.drawRoundRect(x, 5 * u, x + 3 * u, 5 * u + track, 2 * u, 2 * u, fill);
        fill.setColor(withAlpha(look.accent, 150));
        c.drawRoundRect(x, 5 * u + at, x + 3 * u, 5 * u + at + thumb, 2 * u, 2 * u, fill);
    }

    // ---- text and formatting ------------------------------------------------------------------

    private void text(Canvas c, String s, DesignContext.Font font, int color, float size, float x, float y, Paint.Align align) {
        paint.setStyle(Paint.Style.FILL);
        paint.setTypeface(font.typeface == null ? Typeface.DEFAULT : font.typeface);
        paint.setTextSize(size);
        paint.setLetterSpacing(font.tracking);
        paint.setColor(color);
        paint.setTextAlign(align);
        c.drawText(font.apply(s), x, y, paint);
    }

    private float fitSize(String s, DesignContext.Font font, float size, float maxW) {
        paint.setTypeface(font.typeface == null ? Typeface.DEFAULT : font.typeface);
        paint.setLetterSpacing(font.tracking);
        paint.setTextSize(size);
        float tw = paint.measureText(font.apply(s));
        return tw <= maxW ? size : Math.max(size * 0.5f, size * maxW / tw);
    }

    private float width(String s, DesignContext.Font font, float size) {
        paint.setTypeface(font.typeface == null ? Typeface.DEFAULT : font.typeface);
        paint.setLetterSpacing(font.tracking);
        paint.setTextSize(size);
        return paint.measureText(font.apply(s));
    }

    private static String grouped(double value) {
        NumberFormat n = NumberFormat.getIntegerInstance(Locale.getDefault());
        n.setMaximumFractionDigits(0);
        return n.format(value);
    }

    private static String degrees(double value) {
        return String.format(Locale.getDefault(), "%+.1f°", value);
    }

    private static String ra(double hours) {
        double h = (hours % 24 + 24) % 24;
        int hh = (int) Math.floor(h);
        int mm = (int) Math.round((h - hh) * 60);
        if (mm == 60) {
            hh = (hh + 1) % 24;
            mm = 0;
        }
        return hh + "h " + String.format(Locale.getDefault(), "%02dm", mm);
    }

    private static int withAlpha(int color, int alpha) {
        return (color & 0x00FFFFFF) | (Math.max(0, Math.min(255, alpha)) << 24);
    }
}
