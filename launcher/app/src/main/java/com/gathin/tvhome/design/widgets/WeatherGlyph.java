package com.gathin.tvhome.design.widgets;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.drawable.Drawable;
import android.view.View;

import com.airbnb.lottie.LottieComposition;
import com.airbnb.lottie.LottieCompositionFactory;
import com.airbnb.lottie.LottieDrawable;
import com.airbnb.lottie.RenderMode;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;

import java.util.ArrayList;
import java.util.List;

/**
 * Weather conditions as flat geometric marks — discs, capsules, bars and a bolt — in the
 * widget's accent, ink and muted colors. Built once per size, drawn without allocation.
 * Shapes overlap with a cut-out gap rather than outlines so they read as print at any size.
 */
final class WeatherGlyph {

    private final List<Path> paths = new ArrayList<>();
    private final List<Paint> paints = new ArrayList<>();
    /** Animated icon mode: a Meteocons Lottie composition drawn into a size x size box. */
    private LottieDrawable icon;
    private float iconSize;
    private View iconHost;
    private Runnable replay;
    /** Calm between moments: the icon plays one cycle, then rests this long before the next. */
    private static final long REST_MS = 20_000L;

    private WeatherGlyph() {}

    /**
     * An animated Meteocons icon ({@code set} = {@code meteocons-fill} | {@code meteocons-line}),
     * or null when the set is unknown or the asset cannot load (callers fall back to
     * {@link #build}). {@code animate} plays one cycle every {@link #REST_MS}, repainting
     * {@code host} only while it moves (a looping icon would repaint the whole window every
     * frame); otherwise it holds its middle frame, so a row of forecast icons costs nothing.
     */
    static WeatherGlyph icon(Context context, String set, WeatherData.Sky sky, boolean day, int code,
                             float size, View host, boolean animate) {
        if (!"meteocons-fill".equals(set) && !"meteocons-line".equals(set)) return null;
        String name = assetName(sky, day, code);
        LottieComposition composition;
        try {
            composition = LottieCompositionFactory.fromAssetSync(context,
                    "weather-icons/" + set + "/" + name + ".json").getValue();
        } catch (RuntimeException e) {
            composition = null;
        }
        return composition == null ? null : fromComposition(composition, size, host, animate);
    }

    /** The Meteocons asset name for a sky. */
    static String assetName(WeatherData.Sky sky, boolean day, int code) {
        String name;
        switch (sky) {
            case CLEAR: name = day ? "clear-day" : "clear-night"; break;
            case PARTLY: name = day ? "partly-cloudy-day" : "partly-cloudy-night"; break;
            case FOG: name = day ? "fog-day" : "fog-night"; break;
            case DRIZZLE: name = "drizzle"; break;
            case RAIN: name = "rain"; break;
            case SNOW: name = "snow"; break;
            case STORM: name = code == 96 || code == 99 ? "hail" : "thunderstorms-rain"; break;
            default: name = "overcast"; break;
        }
        return name;
    }

    private static WeatherGlyph fromComposition(LottieComposition composition, float size, View host, boolean animate) {
        WeatherGlyph g = new WeatherGlyph();
        LottieDrawable d = new LottieDrawable();
        d.setComposition(composition);
        d.setRenderMode(RenderMode.HARDWARE);
        d.setCallback(new Drawable.Callback() {
            @Override
            public void invalidateDrawable(Drawable who) {
                host.postInvalidateOnAnimation();
            }

            @Override
            public void scheduleDrawable(Drawable who, Runnable what, long when) {
                host.postDelayed(what, Math.max(0, when - android.os.SystemClock.uptimeMillis()));
            }

            @Override
            public void unscheduleDrawable(Drawable who, Runnable what) {
                host.removeCallbacks(what);
            }
        });
        if (animate) {
            g.iconHost = host;
            g.replay = d::playAnimation;
            d.setRepeatCount(0);
            d.addAnimatorListener(new android.animation.AnimatorListenerAdapter() {
                @Override
                public void onAnimationEnd(android.animation.Animator animation) {
                    host.removeCallbacks(g.replay);
                    host.postDelayed(g.replay, REST_MS);
                }
            });
            d.playAnimation();
        } else {
            d.setProgress(0.5f);
        }
        g.icon = d;
        g.iconSize = size;
        return g;
    }

    /** Stops an animated icon; drawing still shows its last frame. */
    void stop() {
        if (iconHost != null && replay != null) iconHost.removeCallbacks(replay);
        if (icon != null) {
            icon.removeAllAnimatorListeners();
            icon.pauseAnimation();
        }
    }

    void draw(Canvas c, float cx, float cy) {
        if (icon != null) {
            // Meteocons fill their box edge to edge; give them the glyph's optical size.
            float s = iconSize * 1.25f;
            c.save();
            c.translate(cx - s / 2f, cy - s / 2f);
            icon.setBounds(0, 0, Math.round(s), Math.round(s));
            icon.draw(c);
            c.restore();
            return;
        }
        c.save();
        c.translate(cx, cy);
        for (int i = 0; i < paths.size(); i++) c.drawPath(paths.get(i), paints.get(i));
        c.restore();
    }

    private void add(Path p, Paint paint) {
        paths.add(p);
        paints.add(paint);
    }

    static WeatherGlyph build(WeatherData.Sky sky, boolean day, float size, int ink, int accent, int muted) {
        WeatherGlyph g = new WeatherGlyph();
        float s = size;
        Paint inkP = DataInk.fill(ink), accentP = DataInk.fill(accent), mutedP = DataInk.fill(muted);
        switch (sky) {
            case CLEAR: {
                g.add(day ? disc(0, 0, 0.30f * s) : crescent(0, 0, 0.30f * s), accentP);
                break;
            }
            case PARTLY: {
                Path cloud = cloud(s * 0.86f, -0.05f * s, 0.10f * s);
                Path body = day ? disc(0.13f * s, -0.15f * s, 0.22f * s) : crescent(0.13f * s, -0.15f * s, 0.22f * s);
                body.op(gap(cloud, s), Path.Op.DIFFERENCE);
                g.add(body, accentP);
                g.add(cloud, inkP);
                break;
            }
            case CLOUDY: {
                Path front = cloud(s * 0.86f, -0.05f * s, 0.10f * s);
                Path back = cloud(s * 0.62f, 0.14f * s, -0.12f * s);
                back.op(gap(front, s), Path.Op.DIFFERENCE);
                g.add(back, mutedP);
                g.add(front, inkP);
                break;
            }
            case FOG: {
                float t = 0.075f * s;
                g.add(bar(-0.34f * s, -0.18f * s, 0.62f * s, t), inkP);
                g.add(bar(-0.26f * s, -0.02f * s, 0.60f * s, t), mutedP);
                g.add(bar(-0.34f * s, 0.14f * s, 0.50f * s, t), inkP);
                g.add(bar(0.22f * s, 0.14f * s, 0.12f * s, t), accentP);
                break;
            }
            case DRIZZLE: {
                g.add(cloud(s * 0.80f, 0, -0.12f * s), inkP);
                Path drops = new Path();
                float r = 0.04f * s;
                for (int i = -1; i <= 1; i++) drops.addCircle(i * 0.16f * s - 0.02f * s, 0.27f * s + (i == 0 ? 0.08f * s : 0), r, Path.Direction.CW);
                g.add(drops, accentP);
                break;
            }
            case RAIN: {
                g.add(cloud(s * 0.80f, 0, -0.12f * s), inkP);
                Path lines = new Path();
                for (int i = -1; i <= 1; i++) {
                    float x = i * 0.16f * s;
                    lines.moveTo(x + 0.04f * s, 0.16f * s);
                    lines.lineTo(x - 0.04f * s, 0.40f * s);
                }
                Paint rain = DataInk.stroke(accent, 0.055f * s);
                g.add(lines, rain);
                break;
            }
            case SNOW: {
                g.add(cloud(s * 0.80f, 0, -0.12f * s), inkP);
                Path flakes = new Path();
                for (int i = -1; i <= 1; i++) {
                    float x = i * 0.18f * s, y = 0.30f * s + (i == 0 ? 0.06f * s : 0);
                    float a = 0.075f * s;
                    for (int k = 0; k < 3; k++) {
                        double th = Math.PI / 2 + k * Math.PI / 3;
                        float dx = (float) Math.cos(th) * a, dy = (float) Math.sin(th) * a;
                        flakes.moveTo(x - dx, y - dy);
                        flakes.lineTo(x + dx, y + dy);
                    }
                }
                g.add(flakes, DataInk.stroke(accent, 0.035f * s));
                break;
            }
            case STORM:
            default: {
                Path cloud = cloud(s * 0.80f, 0, -0.12f * s);
                Path bolt = new Path();
                bolt.moveTo(0.06f * s, 0.02f * s);
                bolt.lineTo(-0.12f * s, 0.27f * s);
                bolt.lineTo(-0.01f * s, 0.27f * s);
                bolt.lineTo(-0.08f * s, 0.46f * s);
                bolt.lineTo(0.14f * s, 0.18f * s);
                bolt.lineTo(0.03f * s, 0.18f * s);
                bolt.lineTo(0.10f * s, 0.02f * s);
                bolt.close();
                cloud.op(gap(bolt, s), Path.Op.DIFFERENCE);
                g.add(cloud, inkP);
                g.add(bolt, accentP);
                break;
            }
        }
        return g;
    }

    private static Path disc(float x, float y, float r) {
        Path p = new Path();
        p.addCircle(x, y, r, Path.Direction.CW);
        return p;
    }

    private static Path crescent(float x, float y, float r) {
        Path p = disc(x, y, r);
        p.op(disc(x + r * 0.46f, y - r * 0.30f, r * 0.84f), Path.Op.DIFFERENCE);
        return p;
    }

    private static Path bar(float x, float y, float w, float t) {
        Path p = new Path();
        p.addRoundRect(new RectF(x, y - t / 2, x + w, y + t / 2), t / 2, t / 2, Path.Direction.CW);
        return p;
    }

    /** A cloud of width {@code w}: a capsule base with two round crowns, centred at (dx, dy). */
    private static Path cloud(float w, float dx, float dy) {
        float h = w * 0.30f;
        Path p = new Path();
        p.addRoundRect(new RectF(-w / 2, 0, w / 2, h), h / 2, h / 2, Path.Direction.CW);
        Path crown = new Path();
        crown.addCircle(-w * 0.10f, 0.02f * w, w * 0.25f, Path.Direction.CW);
        p.op(crown, Path.Op.UNION);
        Path crown2 = new Path();
        crown2.addCircle(w * 0.20f, 0.08f * w, w * 0.17f, Path.Direction.CW);
        p.op(crown2, Path.Op.UNION);
        // Optical centre: the crowns rise ~0.23w above the base.
        Matrix m = new Matrix();
        m.setTranslate(dx, dy - h * 0.15f);
        p.transform(m);
        return p;
    }

    /** The shape grown by a hairline gap, used to cut overlapped shapes. */
    private static Path gap(Path shape, float size) {
        Paint stroker = new Paint();
        stroker.setStyle(Paint.Style.STROKE);
        stroker.setStrokeWidth(Math.max(1.5f, size * 0.07f));
        stroker.setStrokeJoin(Paint.Join.ROUND);
        Path outline = new Path();
        stroker.getFillPath(shape, outline);
        outline.op(shape, Path.Op.UNION);
        return outline;
    }
}
