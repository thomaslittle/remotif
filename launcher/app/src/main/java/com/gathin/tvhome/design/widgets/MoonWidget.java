package com.gathin.tvhome.design.widgets;

import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.PorterDuff;
import android.graphics.PorterDuffColorFilter;
import android.graphics.RectF;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RadialGradient;
import android.graphics.Shader;
import android.text.Layout;
import android.text.TextPaint;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.Style;

import java.util.List;

/**
 * {@code moon}: the locally computed phase. {@code disc} draws the moon with its terminator on
 * the correct side for the viewer's hemisphere, soft limb shading and the phase name; {@code line}
 * typesets "WAXING GIBBOUS · 78%" after a small phase mark.
 */
final class MoonWidget extends DataWidget {

    private static final long HOUR = 3_600_000L;

    private final boolean disc, showName, showIllumination, textured, hourly;
    private NasaMoon.Frame nasa;
    private boolean fetching;
    private long nextAttempt;
    private Bitmap artwork;
    private final Paint artworkPaint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
    private Astro.MoonPhase phase;
    private boolean south;

    // Layout cache.
    private float cx, cy, r;
    private Path lit;
    private Paint dark, litPaint, rim;
    private DataInk.Block name;
    private float nameX, nameY;
    private String illum;
    private TextPaint illumPaint;
    private float illumX, illumBase;
    private List<DataInk.Run> runs;
    private float runsX, runsY;

    MoonWidget(WidgetNode node, Style style, DesignContext ctx) {
        super(node, style, ctx);
        disc = !"line".equals(style.prop("style", "disc"));
        showName = style.prop("showName", true);
        showIllumination = style.prop("showIllumination", true);
        String mode = style.prop("artwork", "flat");
        hourly = "nasa_hourly".equals(mode);
        textured = hourly || "nasa_nearside".equals(mode);
        if (textured) {
            artwork = Artwork.builtin(ctx.android(), Artwork.LUNAR_NEARSIDE);
            artworkPaint.setColorFilter(new PorterDuffColorFilter(style.color, PorterDuff.Mode.MULTIPLY));
        }
    }

    @Override
    void onStart() {
        DesignContext.Place place = style.place();
        south = place != null && place.latitude < 0;
        update();
        everyMinute(this::update);
    }

    @Override
    void onStop() { fetching = false; }

    private void update() {
        long now = System.currentTimeMillis();
        if (hourly && !fetching && now >= nextAttempt && !usable()) {
            fetching = true;
            work(() -> NasaMoon.get(ctx.android(), System.currentTimeMillis()), result -> {
                fetching = false;
                nasa = result;
                // A stale frame still illustrates the last hour, but only the current hour is "live".
                nextAttempt = result.time == Math.floorDiv(System.currentTimeMillis(), HOUR) * HOUR
                        && result.image != null ? 0 : System.currentTimeMillis() + 300_000L;
                diagnose(result);
                update(); relayout();
            });
        }
        Astro.MoonPhase next = Astro.moon(usable() ? nasa.time : now);
        boolean changed = phase == null || !phase.name.equals(next.name) || phase.percent() != next.percent();
        phase = next;
        if (changed) {
            if (!hasData) dataReady();
            else relayout();
        } else if (disc) {
            // Terminator drifts continuously; redraw the disc quietly.
            relayout();
        }
    }

    /** The NASA frame is usable only when it is the current hour's image. */
    private boolean usable() {
        return nasa != null && nasa.image != null
                && nasa.time == Math.floorDiv(System.currentTimeMillis(), HOUR) * HOUR;
    }

    private void diagnose(NasaMoon.Frame f) {
        com.google.gson.JsonObject status = new com.google.gson.JsonObject();
        status.addProperty("type", "moon");
        status.addProperty("source", "NASA SVS Dial-A-Moon model");
        status.addProperty("state", f.state);
        status.addProperty("frameTime", f.time);
        status.addProperty("checkedAt", f.checkedAt);
        status.addProperty("fallback", f.image == null ? "bundled near-side; local phase" : "none");
        status.addProperty("refreshIntervalMs", HOUR);
        add(status, "illuminationPercent", f.phase());
        add(status, "obscurationPercent", f.obscuration());
        add(status, "ageDays", f.age());
        add(status, "distanceKm", f.distance());
        add(status, "angularDiameterArcsec", f.diameter());
        add(status, "raHours", f.ra());
        add(status, "decDegrees", f.dec());
        add(status, "subsolarLonDeg", f.subsolarLon());
        add(status, "subsolarLatDeg", f.subsolarLat());
        add(status, "subearthLonDeg", f.subearthLon());
        add(status, "subearthLatDeg", f.subearthLat());
        add(status, "brightLimbAngleDeg", f.posAngle());
        com.gathin.tvhome.design.WidgetDiagnostics.put(ctx.android(), node.id(), status);
    }

    private static void add(com.google.gson.JsonObject o, String key, double value) {
        if (Double.isFinite(value)) o.addProperty(key, value);
    }

    private String percentText() {
        return (usable() && Double.isFinite(nasa.phase()) ? Math.round(nasa.phase()) : phase.percent()) + "%";
    }

    @Override
    void layout(float w, float h) {
        lit = null;
        name = null;
        illum = null;
        runs = null;
        if (disc) layoutDisc(w, h);
        else layoutLine(w, h);
    }

    private void layoutDisc(float w, float h) {
        boolean anyText = showName || showIllumination;
        boolean horizontal = !anyText || w >= h * 1.45f;
        TextPaint label = DataInk.text(style.font2, style.muted);
        float lh2 = DataInk.lineHeight(label);
        float gap = ctx.px(18);
        if (!anyText) {
            r = Math.min(w, h) / 2f;
            cx = DataInk.left(style.align, w, r * 2) + r;
            cy = h / 2f;
        } else if (horizontal) {
            float d = Math.min(h, w * 0.44f);
            r = d / 2f;
            float textW = w - d - gap;
            name = showName ? DataInk.block(style.font.apply(phase.name), style.font, style.color, (int) textW,
                    h - (showIllumination ? lh2 + ctx.px(6) : 0), Layout.Alignment.ALIGN_NORMAL, 0.72f, 2) : null;
            illumPaint = label;
            illum = showIllumination ? DataInk.fit(label, textW,
                    style.font2.apply(percentText() + " illuminated"), style.font2.apply(percentText() + " lit"), percentText()) : null;
            float textH = (name == null ? 0 : name.height()) + (illum == null ? 0 : lh2 + (name == null ? 0 : ctx.px(6)));
            float tw = Math.max(name == null ? 0 : lineWidth(name), illum == null ? 0 : DataInk.width(label, illum));
            float x0 = DataInk.left(style.align, w, d + gap + tw);
            cx = x0 + r;
            cy = h / 2f;
            float ty = (h - textH) / 2f;
            nameX = x0 + d + gap;
            nameY = ty;
            illumX = nameX;
            illumBase = DataInk.baseline(label, ty + (name == null ? 0 : name.height() + ctx.px(6)));
        } else {
            // Stacked: the name takes one line if it fits at 80%, otherwise two; the disc gets the rest.
            Layout.Alignment center = Layout.Alignment.ALIGN_CENTER;
            float line = DataInk.lineHeight(DataInk.text(style.font, style.color)) * style.font.lineHeight;
            String n = style.font.apply(phase.name);
            DataInk.Block one = showName ? DataInk.block(n, style.font, style.color, (int) w, line * 1.05f, center, 0.8f, 1) : null;
            boolean twoLines = one != null && one.layout.getText().toString().endsWith(DataInk.ELLIPSIS);
            name = !showName ? null : twoLines
                    ? DataInk.block(n, style.font, style.color, (int) w, line * 2.1f, center, 0.75f, 2) : one;
            float textH = (name == null ? 0 : name.height()) + (showIllumination ? lh2 : 0) + ctx.px(10);
            float d = Math.max(ctx.px(24), Math.min(w, h - textH));
            r = d / 2f;
            cx = w / 2f;
            cy = r;
            nameX = 0;
            nameY = d + ctx.px(10);
            illumPaint = label;
            illum = showIllumination ? DataInk.fit(label, w, style.font2.apply(percentText() + " illuminated"),
                    style.font2.apply(percentText() + " lit"), percentText()) : null;
            illumX = (w - (illum == null ? 0 : DataInk.width(label, illum))) / 2f;
            illumBase = DataInk.baseline(label, nameY + (name == null ? 0 : name.height()));
        }
        buildDisc();
    }

    private static float lineWidth(DataInk.Block b) {
        float m = 0;
        for (int i = 0; i < b.layout.getLineCount(); i++) m = Math.max(m, b.layout.getLineWidth(i));
        return m;
    }

    private void layoutLine(float w, float h) {
        TextPaint ink = DataInk.text(style.font, style.color);
        TextPaint dim = DataInk.text(style.font, style.muted);
        String n = style.font.apply(phase.name);
        String p = percentText();
        List<DataInk.Run> full = WeatherWidget.join(ink, dim, DataInk.DOT, showName ? n : null, showIllumination ? p : null);
        if (full.isEmpty()) full = DataInk.runs(n, ink);
        float lh = DataInk.height(full);
        float mark = DataInk.capHeight(ink) * 1.25f;
        float gap = ctx.px(10);
        boolean withMark = DataInk.width(full) + mark + gap <= w;
        runs = withMark ? full : DataInk.fitRuns(w, full, DataInk.runs(n, ink), DataInk.runs(p, ink));
        float total = DataInk.width(runs) + (withMark ? mark + gap : 0);
        float x = DataInk.left(style.align, w, total);
        runsY = DataInk.top(style.valign, h, lh);
        if (withMark) {
            r = mark / 2f;
            cx = x + r;
            // Optically centred on the capitals.
            cy = DataInk.baseline(ink, runsY) - DataInk.capHeight(ink) / 2f;
            x += mark + gap;
            buildDisc();
        }
        runsX = x;
    }

    /** Lit region bounded by the limb on the lit side and the terminator half-ellipse. */
    private void buildDisc() {
        double k = phase.illumination;
        // Waxing: lit on the right in the northern hemisphere, on the left in the southern.
        float side = (phase.waxing ^ south) ? 1f : -1f;
        Path p = new Path();
        int steps = 48;
        for (int i = 0; i <= steps; i++) {
            double a = -Math.PI / 2 + Math.PI * i / steps;
            float x = (float) (Math.cos(a) * r) * side, y = (float) (Math.sin(a) * r);
            if (i == 0) p.moveTo(cx + x, cy + y);
            else p.lineTo(cx + x, cy + y);
        }
        for (int i = 0; i <= steps; i++) {
            double a = Math.PI / 2 - Math.PI * i / steps;
            float x = (float) ((1 - 2 * k) * Math.cos(a) * r) * side, y = (float) (Math.sin(a) * r);
            p.lineTo(cx + x, cy + y);
        }
        p.close();
        lit = p;
        dark = DataInk.fill(DataInk.alpha(style.color, 0.11f));
        litPaint = DataInk.fill(style.color);
        // Gentle limb darkening, brightest towards the lit limb.
        litPaint.setShader(new RadialGradient(cx + side * r * 0.22f, cy - r * 0.18f, r * 1.25f,
                new int[] {style.color, style.color, DataInk.alpha(style.color, 0.74f)},
                new float[] {0f, 0.45f, 1f}, Shader.TileMode.CLAMP));
        rim = DataInk.stroke(DataInk.alpha(style.color, 0.22f), Math.max(1f, ctx.px(1)));
    }

    @Override
    void draw(Canvas c, float w, float h) {
        if (lit != null) {
            c.drawCircle(cx, cy, r, dark);
            if (textured && artwork != null) {
                c.save();
                if (hourly && usable()) {
                    Path circle = new Path(); circle.addCircle(cx, cy, r, Path.Direction.CW); c.clipPath(circle);
                } else c.clipPath(lit);
                if (south) c.rotate(180, cx, cy);
                c.drawBitmap(hourly && usable() ? nasa.image : artwork, null, new RectF(cx-r, cy-r, cx+r, cy+r), artworkPaint);
                c.restore();
            } else {
                c.drawPath(lit, litPaint);
            }
            if (r > ctx.px(14)) c.drawCircle(cx, cy, r - rim.getStrokeWidth() / 2, rim);
        }
        if (name != null) name.draw(c, nameX, nameY);
        if (illum != null) c.drawText(illum, illumX, illumBase, illumPaint);
        if (runs != null) DataInk.drawRuns(c, runs, runsX, runsY);
    }
}
