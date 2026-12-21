package com.gathin.tvhome.design.widgets;

import android.animation.ValueAnimator;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.text.TextPaint;
import android.view.animation.LinearInterpolator;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.Style;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * {@code iss}: the International Space Station from wheretheiss.at every 10 s.
 * {@code map}: an equirectangular plate (30° graticule, emphasised equator, Natural Earth land,
 * night side shaded) with the last {@code trail} minutes of ground track fading in accent, a
 * pulsing position mark and a LAT / LON / ALT / VEL readout. {@code readout}: three typeset lines.
 */
final class IssWidget extends DataWidget {

    private static final long POLL_MS = 10_000L;

    private final boolean map;
    private final int trailMinutes;

    /** Ground track: {epochSeconds, lat, lon}, oldest first. */
    private final List<double[]> track = new ArrayList<>();
    private Feeds.IssFix fix, prevFix;
    private boolean backfilled;

    // Map layer (static between minutes) and per-fix layers.
    private Bitmap plate;
    private float plateW, plateH;
    private boolean plateStale = true;
    private GeoMap geo;
    private final List<Path> trailPaths = new ArrayList<>();
    private final List<Paint> trailPaints = new ArrayList<>();
    private Paint dot, ring, cross;
    private ValueAnimator pulse;
    private float pulseT;

    // Readout.
    private final List<DataInk.Run[]> readout = new ArrayList<>();
    private final List<float[]> readoutPos = new ArrayList<>();

    IssWidget(WidgetNode node, Style style, DesignContext ctx) {
        super(node, style, ctx);
        map = !"readout".equals(style.prop("style", "map"));
        trailMinutes = Math.max(0, Math.min(180, style.prop("trail", 45)));
    }

    @Override
    void onStart() {
        every(POLL_MS, this::poll);
        if (map) {
            if (trailMinutes > 0 && !backfilled) backfill();
            everyMinute(() -> {
                plateStale = true;
                relayout();
            });
            startPulse();
        }
    }

    @Override
    void onStop() {
        if (pulse != null) pulse.cancel();
    }

    @Override
    void onDetached() {
        if (pulse != null) pulse.cancel();
    }

    private void startPulse() {
        if (pulse != null) pulse.cancel();
        if (!ValueAnimator.areAnimatorsEnabled()) return;
        pulse = ValueAnimator.ofFloat(0f, 1f);
        pulse.setDuration(2400);
        pulse.setRepeatCount(ValueAnimator.INFINITE);
        pulse.setInterpolator(new LinearInterpolator());
        pulse.addUpdateListener(a -> {
            pulseT = (float) a.getAnimatedValue();
            if (hasData && view.isShown()) view.invalidate();
        });
        pulse.start();
    }

    private void poll() {
        load(Feeds.ISS_NOW, POLL_MS - 1500, "iss-now", body -> {
            List<Feeds.IssFix> f = Feeds.parseIss(body);
            return f.isEmpty() ? null : f;
        }, this::accept);
    }

    /** Fills the trail on first start with ten past positions from the positions endpoint. */
    private void backfill() {
        long now = System.currentTimeMillis() / 1000;
        long span = trailMinutes * 60L;
        long[] ts = new long[10];
        for (int i = 0; i < ts.length; i++) ts[i] = now - span + span * i / ts.length;
        load(Feeds.issPositionsUrl(ts), 60_000L, "iss-trail", body -> {
            List<Feeds.IssFix> f = Feeds.parseIss(body);
            return f.isEmpty() ? null : f;
        }, fixes -> {
            backfilled = true;
            retainLoads(java.util.Set.of("iss-now"));
            accept(fixes);
        });
    }

    private void accept(List<Feeds.IssFix> fixes) {
        boolean changed = false;
        for (Feeds.IssFix f : fixes) {
            if (!track.isEmpty() && f.time <= (long) track.get(track.size() - 1)[0]) {
                // Older than the newest point: insert in order (backfill arriving after polls).
                if (insertOlder(f)) changed = true;
                continue;
            }
            if (!track.isEmpty()) {
                double[] last = track.get(track.size() - 1);
                for (double[] p : GeoMap.between((long) last[0], last[1], last[2], f.time, f.latitude, f.longitude, 60)) {
                    track.add(new double[] {Double.NaN, p[0], p[1]});
                }
            }
            track.add(new double[] {f.time, f.latitude, f.longitude});
            if (fix == null || f.time > fix.time) {
                prevFix = fix;
                fix = f;
            }
            changed = true;
        }
        if (!changed || fix == null) return;
        prune();
        if (!hasData) dataReady();
        else relayout();
    }

    /** Rebuilds the track when older fixes arrive after newer ones. */
    private boolean insertOlder(Feeds.IssFix f) {
        List<double[]> fixesOnly = new ArrayList<>();
        for (double[] p : track) if (!Double.isNaN(p[0])) fixesOnly.add(p);
        for (double[] p : fixesOnly) if ((long) p[0] == f.time) return false;
        fixesOnly.add(new double[] {f.time, f.latitude, f.longitude});
        fixesOnly.sort((a, b) -> Double.compare(a[0], b[0]));
        track.clear();
        for (double[] p : fixesOnly) {
            if (!track.isEmpty()) {
                double[] last = track.get(track.size() - 1);
                for (double[] q : GeoMap.between((long) last[0], last[1], last[2], (long) p[0], p[1], p[2], 60)) {
                    track.add(new double[] {Double.NaN, q[0], q[1]});
                }
            }
            track.add(p);
        }
        return true;
    }

    /** Drops points older than the trail window (interpolated points inherit their neighbours' age). */
    private void prune() {
        long cutoff = (fix == null ? System.currentTimeMillis() / 1000 : fix.time) - trailMinutes * 60L;
        int firstKeep = 0;
        for (int i = 0; i < track.size(); i++) {
            double t = track.get(i)[0];
            if (!Double.isNaN(t)) {
                if (t >= cutoff) break;
                firstKeep = i;
            }
        }
        if (firstKeep > 0) track.subList(0, firstKeep).clear();
        while (track.size() > 2000) track.remove(0);
    }

    // ---- layout ---------------------------------------------------------------------------------

    @Override
    void layout(float w, float h) {
        readout.clear();
        readoutPos.clear();
        if (!map) {
            layoutReadoutText(w, h);
            return;
        }
        TextPaint label = DataInk.text(style.font2, style.muted);
        TextPaint value = DataInk.text(style.font, style.color);
        float readH = DataInk.lineHeight(label) + ctx.px(4) + DataInk.lineHeight(value);
        boolean withReadout = h - readH - ctx.px(16) >= ctx.px(60);
        float mapH = withReadout ? h - readH - ctx.px(16) : h;
        GeoMap next = GeoMap.fit(0, 0, w, mapH);
        if (plate == null || plateStale || plateW != w || plateH != mapH) {
            geo = next;
            buildPlate(w, mapH);
            plateW = w;
            plateH = mapH;
            plateStale = false;
        }
        buildTrail();
        if (withReadout) layoutReadoutRow(w, h - readH, label, value);
    }

    private void buildPlate(float w, float h) {
        int bw = Math.max(1, Math.round(w)), bh = Math.max(1, Math.round(h));
        if (plate == null || plate.getWidth() != bw || plate.getHeight() != bh) {
            if (plate != null) plate.recycle();
            plate = Bitmap.createBitmap(bw, bh, Bitmap.Config.ARGB_8888);
        } else {
            plate.eraseColor(0);
        }
        Canvas c = new Canvas(plate);
        float hair = Math.max(1f, ctx.px(1));
        c.clipRect(geo.left, geo.top, geo.left + geo.width, geo.top + geo.height);

        // Land.
        Paint land = DataInk.fill(DataInk.alpha(style.color, 0.085f));
        Paint coast = DataInk.stroke(DataInk.alpha(style.color, 0.20f), hair * 0.8f);
        Path landPath = new Path();
        for (float[] ring : GeoMap.coastline()) {
            for (int i = 0; i < ring.length; i += 2) {
                float x = geo.x(ring[i]), y = geo.y(ring[i + 1]);
                if (i == 0) landPath.moveTo(x, y);
                else landPath.lineTo(x, y);
            }
            landPath.close();
        }
        c.drawPath(landPath, land);
        c.drawPath(landPath, coast);

        // Night side.
        double[] sun = Astro.subsolar(System.currentTimeMillis());
        Path night = new Path();
        boolean south = GeoMap.nightIsSouth(sun[0]);
        float edge = south ? geo.top + geo.height + 2 : geo.top - 2;
        night.moveTo(geo.left - 2, edge);
        for (int lon = -180; lon <= 180; lon += 2) {
            night.lineTo(geo.x(lon), geo.y(GeoMap.terminatorLatitude(lon, sun[0], sun[1])));
        }
        night.lineTo(geo.left + geo.width + 2, edge);
        night.close();
        c.drawPath(night, DataInk.fill(0x2E000000));

        // Graticule every 30°, equator emphasised.
        Paint grid = DataInk.stroke(DataInk.alpha(style.muted, 0.32f), hair);
        grid.setStrokeCap(Paint.Cap.BUTT);
        Paint equator = DataInk.stroke(DataInk.alpha(style.muted, 0.75f), hair);
        equator.setStrokeCap(Paint.Cap.BUTT);
        for (int lon = -150; lon <= 150; lon += 30) c.drawLine(geo.x(lon), geo.top, geo.x(lon), geo.top + geo.height, grid);
        for (int lat = -60; lat <= 60; lat += 30) {
            if (lat == 0 || lat >= geo.latTop || lat <= geo.latBottom) continue;
            c.drawLine(geo.left, geo.y(lat), geo.left + geo.width, geo.y(lat), grid);
        }
        c.drawLine(geo.left, geo.y(0), geo.left + geo.width, geo.y(0), equator);
        // Ticks for the prime meridian and the map frame's ends.
        Paint frame = DataInk.stroke(DataInk.alpha(style.muted, 0.5f), hair);
        frame.setStrokeCap(Paint.Cap.BUTT);
        c.drawLine(geo.left, geo.top + hair / 2, geo.left + geo.width, geo.top + hair / 2, frame);
        c.drawLine(geo.left, geo.top + geo.height - hair / 2, geo.left + geo.width, geo.top + geo.height - hair / 2, frame);
    }

    private void buildTrail() {
        trailPaths.clear();
        trailPaints.clear();
        float width = Math.max(1.5f, ctx.px(2.4));
        dot = DataInk.fill(style.accent);
        ring = DataInk.stroke(style.accent, Math.max(1f, ctx.px(1.6)));
        cross = DataInk.stroke(DataInk.alpha(style.accent, 0.28f), Math.max(1f, ctx.px(1)));
        cross.setStrokeCap(Paint.Cap.BUTT);
        int n = track.size();
        if (n < 2 || geo == null) return;
        int chunks = Math.min(14, n - 1);
        int per = (int) Math.ceil((n - 1) / (double) chunks);
        for (int k = 0; k < chunks; k++) {
            int from = k * per, to = Math.min(n - 1, from + per);
            if (from >= to) break;
            Path p = new Path();
            double[] a = track.get(from);
            p.moveTo(geo.x(a[2]), geo.y(a[1]));
            for (int i = from + 1; i <= to; i++) {
                double[] prev = track.get(i - 1), q = track.get(i);
                if (Math.abs(q[2] - prev[2]) > 180) {
                    // Crossing the antimeridian: finish at the edge and resume on the other side.
                    double lonEdge = prev[2] > 0 ? 180 : -180;
                    double f = (lonEdge - prev[2]) / ((q[2] + (prev[2] > 0 ? 360 : -360)) - prev[2]);
                    double latEdge = prev[1] + (q[1] - prev[1]) * f;
                    p.lineTo(geo.x(lonEdge), geo.y(latEdge));
                    p.moveTo(geo.x(-lonEdge), geo.y(latEdge));
                }
                p.lineTo(geo.x(q[2]), geo.y(q[1]));
            }
            float age = (k + 1) / (float) chunks;
            Paint paint = DataInk.stroke(DataInk.alpha(style.accent, 0.08f + 0.82f * age * age), width);
            trailPaths.add(p);
            trailPaints.add(paint);
        }
    }

    private void layoutReadoutRow(float w, float top, TextPaint label, TextPaint value) {
        Locale loc = Locale.getDefault();
        float colW = w / 4f;
        float inner = colW - ctx.px(10);
        // Tabular: units live in the labels so the values stay short and aligned.
        String[][] cols = {
                {"Lat", Feeds.latitude(fix.latitude, 1, loc), Feeds.latitude(fix.latitude, 0, loc)},
                {"Lon", Feeds.longitude(fix.longitude, 1, loc), Feeds.longitude(fix.longitude, 0, loc)},
                {"Alt km", Feeds.integer(Math.round(fix.altitudeKm), loc), Feeds.integer(Math.round(fix.altitudeKm), loc)},
                {"Vel km/h", Feeds.integer(Math.round(fix.velocityKmh), loc), Feeds.integer(Math.round(fix.velocityKmh), loc)},
        };
        String[] unitLabels = {"Lat", "Lon", "Km", "Km/h"};
        float lh = DataInk.lineHeight(label) + ctx.px(4);
        for (int i = 0; i < cols.length; i++) {
            if (Double.isNaN(i == 2 ? fix.altitudeKm : i == 3 ? fix.velocityKmh : 0)) continue;
            String v = cols[i][1], l = cols[i][0];
            if (DataInk.width(value, v) > inner) {
                v = cols[i][2];
                l = unitLabels[i];
            }
            v = DataInk.truncate(value, v, inner);
            float x = i * colW;
            readout.add(new DataInk.Run[] {new DataInk.Run(style.font2.apply(l), label)});
            readoutPos.add(new float[] {x, DataInk.baseline(label, top)});
            readout.add(new DataInk.Run[] {new DataInk.Run(v, value)});
            readoutPos.add(new float[] {x, DataInk.baseline(value, top + lh)});
        }
    }

    private void layoutReadoutText(float w, float h) {
        Locale loc = Locale.getDefault();
        TextPaint eyebrow = DataInk.text(style.font2, style.accent);
        TextPaint dim = DataInk.text(style.font2, style.muted);
        TextPaint value = DataInk.text(style.font, style.color);
        String state = "daylight".equals(fix.visibility) ? "In sunlight" : "eclipsed".equals(fix.visibility) ? "In Earth’s shadow" : "";
        List<DataInk.Run> l1 = WeatherWidget.join(eyebrow, dim, DataInk.DOT, style.font2.apply("Space station"),
                state.isEmpty() ? null : style.font2.apply(state));
        if (DataInk.width(l1) > w) l1 = DataInk.runs(style.font2.apply("ISS"), eyebrow);
        String pos = Feeds.latitude(fix.latitude, 2, loc) + "   " + Feeds.longitude(fix.longitude, 2, loc);
        if (DataInk.width(value, pos) > w) pos = Feeds.latitude(fix.latitude, 1, loc) + "  " + Feeds.longitude(fix.longitude, 1, loc);
        List<DataInk.Run> l2 = DataInk.runs(DataInk.truncate(value, pos, w), value);
        String alt = Feeds.integer(Math.round(fix.altitudeKm), loc), vel = Feeds.integer(Math.round(fix.velocityKmh), loc);
        List<DataInk.Run> l3 = DataInk.fitRuns(w,
                DataInk.runs(style.font2.apply(alt + " km up" + DataInk.DOT + vel + " km/h"), dim),
                DataInk.runs(style.font2.apply(alt + " km" + DataInk.DOT + vel + " km/h"), dim));
        List<List<DataInk.Run>> lines = new ArrayList<>();
        lines.add(l1);
        lines.add(l2);
        if (!Double.isNaN(fix.altitudeKm) && !Double.isNaN(fix.velocityKmh)) lines.add(l3);
        float gap = ctx.px(4);
        float total = 0;
        for (List<DataInk.Run> l : lines) total += DataInk.height(l) + gap;
        if (total - gap > h && lines.size() > 2) {
            lines.remove(0);
            total = 0;
            for (List<DataInk.Run> l : lines) total += DataInk.height(l) + gap;
        }
        float y = DataInk.top(style.valign, h, total - gap);
        for (List<DataInk.Run> l : lines) {
            float x = DataInk.left(style.align, w, DataInk.width(l));
            readout.add(l.toArray(new DataInk.Run[0]));
            readoutPos.add(new float[] {x, y});
            y += DataInk.height(l) + gap;
        }
    }

    // ---- draw -----------------------------------------------------------------------------------

    @Override
    void draw(Canvas c, float w, float h) {
        if (map && plate != null && geo != null) {
            c.drawBitmap(plate, 0, 0, null);
            c.save();
            c.clipRect(geo.left, geo.top, geo.left + geo.width, geo.top + geo.height);
            for (int i = 0; i < trailPaths.size(); i++) c.drawPath(trailPaths.get(i), trailPaints.get(i));
            double[] at = position();
            float x = geo.x(at[1]), y = geo.y(at[0]);
            c.drawLine(geo.left, y, geo.left + geo.width, y, cross);
            c.drawLine(x, geo.top, x, geo.top + geo.height, cross);
            float r = Math.max(2.5f, ctx.px(4.5));
            if (pulse != null && pulse.isRunning()) {
                float e = 1 - (1 - pulseT) * (1 - pulseT);
                ring.setAlpha(Math.round(200 * (1 - pulseT)));
                c.drawCircle(x, y, r + e * ctx.px(18), ring);
            } else {
                ring.setAlpha(110);
                c.drawCircle(x, y, r + ctx.px(7), ring);
            }
            c.drawCircle(x, y, r, dot);
            c.restore();
            for (int i = 0; i < readout.size(); i++) {
                float[] pos = readoutPos.get(i);
                for (DataInk.Run run : readout.get(i)) c.drawText(run.text, pos[0], pos[1], run.paint);
            }
            return;
        }
        for (int i = 0; i < readout.size(); i++) {
            float[] pos = readoutPos.get(i);
            float x = pos[0];
            List<DataInk.Run> l = java.util.Arrays.asList(readout.get(i));
            DataInk.drawRuns(c, l, x, pos[1]);
        }
    }

    /** Current {lat, lon}: the last fix dead-reckoned (≤15 s) along the last observed motion. */
    private double[] position() {
        if (fix == null) return new double[] {0, 0};
        if (prevFix == null || fix.time - prevFix.time <= 0 || fix.time - prevFix.time > 120) {
            return new double[] {fix.latitude, fix.longitude};
        }
        double dt = Math.min(15, System.currentTimeMillis() / 1000.0 - fix.time);
        if (dt <= 0) return new double[] {fix.latitude, fix.longitude};
        double span = fix.time - prevFix.time;
        double dLat = (fix.latitude - prevFix.latitude) / span;
        double dLon = GeoMap.wrap(fix.longitude - prevFix.longitude) / span;
        double lat = Math.max(-90, Math.min(90, fix.latitude + dLat * dt));
        return new double[] {lat, GeoMap.wrap(fix.longitude + dLon * dt)};
    }
}
