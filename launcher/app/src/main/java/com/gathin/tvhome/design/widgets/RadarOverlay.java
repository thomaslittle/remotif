package com.gathin.tvhome.design.widgets;

import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.Typeface;
import android.view.View;

import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DetailLook;

import java.util.Locale;

/**
 * The lightweight Meridian overlay above the native MapLibre map: title, mode, legends, frame
 * timeline, freshness and remote-help strip. It deliberately draws no radar imagery itself.
 */
final class RadarOverlay extends View {
    private static final int[] DBZ_COLORS = {
            0xFF7C93A8, 0xFF38BDF8, 0xFF22C55E, 0xFFEAB308, 0xFFF97316, 0xFFEF4444, 0xFFD946EF
    };

    private final DesignContext ctx;
    private final DetailLook look;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path path = new Path();

    LibreWxr.Metadata meta;
    LibreWxr.Config config = LibreWxr.Config.defaults();
    String place = "";
    int index;
    boolean playing = true;
    boolean stale;
    boolean nowcast;
    String staleNote = "";
    String error = "";
    String alert;
    boolean cellsOn;
    boolean lightningOn;

    RadarOverlay(DesignContext ctx, DetailLook look) {
        super(ctx.android());
        this.ctx = ctx;
        this.look = look;
        setWillNotDraw(false);
        setFocusable(false);
        setClickable(false);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
    }

    void refresh() { invalidate(); }

    @Override
    protected void onDraw(Canvas c) {
        float w = getWidth(), h = getHeight();
        if (w <= 0 || h <= 0) return;
        float u = Math.max(0.75f, look.unit);
        float pad = Math.max(16 * u, Math.min(w * 0.03f, 38 * u));
        float base = Math.max(12 * u, Math.min(h * 0.027f, 26 * u));

        drawScrims(c, w, h, base, u);
        drawHeader(c, w, pad, base, u);
        drawLegend(c, w, h, pad, base, u);
        drawTimeline(c, w, h, pad, base, u);
        drawStatus(c, w, h, pad, base, u);
    }

    private void drawScrims(Canvas c, float w, float h, float base, float u) {
        paint.setShader(new LinearGradient(0, 0, 0, base * 5.6f,
                0xE6070E16, 0x00070E16, Shader.TileMode.CLAMP));
        c.drawRect(0, 0, w, base * 5.6f, paint);
        paint.setShader(new LinearGradient(0, h - base * 5.4f, 0, h,
                0x00070E16, 0xF2070E16, Shader.TileMode.CLAMP));
        c.drawRect(0, h - base * 5.4f, w, h, paint);
        paint.setShader(null);

        // A hairline accent keeps the window tied to the shared Meridian border.
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(0x44FFFFFF);
        c.drawRect(0, 0, w, Math.max(1, u), paint);
    }

    private void drawHeader(Canvas c, float w, float pad, float base, float u) {
        float x = pad;
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(look.accent);
        c.drawRect(x, base * 0.95f, x + Math.max(2, 3 * u), base * 2.25f, paint);
        x += Math.max(8, 12 * u);

        paint.setTypeface(look.title.typeface);
        paint.setTextSize(base * 1.12f);
        paint.setColor(look.text);
        paint.setLetterSpacing(0.08f);
        c.drawText("RADAR", x, base * 2.1f, paint);
        paint.setLetterSpacing(0);

        float dot = base * 0.24f;
        paint.setColor(meta == null ? look.muted : stale ? 0xFFF59E0B : 0xFF34D399);
        c.drawCircle(x + dot, base * 2.78f, dot, paint);

        paint.setTypeface(look.body.typeface);
        paint.setTextSize(base * 0.66f);
        paint.setColor(meta == null ? look.muted : stale ? 0xFFFBBF24 : look.muted);
        String sub = (place == null || place.isEmpty() ? "Weather radar" : place)
                + " · LIBREWXR" + (meta == null ? " · CONNECTING" : stale ? " · STALE" : " · LIVE");
        c.drawText(fit(paint, sub, w * 0.55f), x + dot * 3f, base * 2.92f, paint);

        // Mode chip, right aligned.
        String mode = "REFLECTIVITY · LIBREWXR";
        paint.setTypeface(Typeface.create(look.label.typeface, Typeface.BOLD));
        paint.setTextSize(base * 0.62f);
        float tw = paint.measureText(mode);
        float bh = base * 1.55f, bw = tw + base * 1.5f;
        RectF chip = new RectF(w - pad - bw, base * 1.15f, w - pad, base * 1.15f + bh);
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(0xB30A121B);
        c.drawRoundRect(chip, bh / 2, bh / 2, paint);
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(Math.max(1, u));
        paint.setColor((look.accent & 0x00FFFFFF) | 0x99000000);
        c.drawRoundRect(chip, bh / 2, bh / 2, paint);
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(look.accent);
        c.drawText(mode, chip.left + base * 0.75f, chip.centerY() + base * 0.23f, paint);

        if (nowcast) {
            String tag = LibreWxr.nowcastLabel(meta, index);
            if (!tag.isEmpty()) {
                paint.setTextSize(base * 0.56f);
                float tagW = paint.measureText(tag) + base * 1.2f;
                RectF pill = new RectF(w - pad - tagW, chip.bottom + base * 0.55f,
                        w - pad, chip.bottom + base * 0.55f + base * 1.3f);
                paint.setColor(0xD91E3A5F);
                c.drawRoundRect(pill, pill.height() / 2, pill.height() / 2, paint);
                paint.setColor(0xFF7DD3FC);
                c.drawText(tag, pill.left + base * 0.6f, pill.centerY() + base * 0.2f, paint);
            }
        }
    }

    private void drawLegend(Canvas c, float w, float h, float pad, float base, float u) {
        float panelW = Math.min(w * 0.245f, 300 * u);
        float row = base * 1.55f;
        int rows = 1;
        if (cellsOn) rows += 2;
        if (lightningOn) rows += 1;
        if (config.alerts() && alert != null) rows += 1;
        float panelH = base * 2.3f + row * rows + base * 2.0f;
        float left = w - pad - panelW;
        float top = base * 5.0f;
        if (meta == null) return;

        RectF panel = new RectF(left, top, w - pad, top + panelH);
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(0xD90A121B);
        c.drawRoundRect(panel, base * 0.8f, base * 0.8f, paint);
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(Math.max(1, u));
        paint.setColor(0x33FFFFFF);
        c.drawRoundRect(panel, base * 0.8f, base * 0.8f, paint);
        paint.setStyle(Paint.Style.FILL);

        float x = left + base * 1.1f;
        float y = top + base * 1.5f;
        paint.setTypeface(Typeface.create(look.label.typeface, Typeface.BOLD));
        paint.setTextSize(base * 0.58f);
        paint.setColor(look.muted);
        paint.setLetterSpacing(0.05f);
        c.drawText("REFLECTIVITY · dBZ", x, y, paint);
        paint.setLetterSpacing(0);

        y += base * 0.75f;
        float barH = Math.max(8 * u, base * 0.55f), gap = base * 0.18f;
        float seg = (panelW - base * 2.2f - gap * 6) / 7f;
        for (int i = 0; i < 7; i++) {
            paint.setColor(DBZ_COLORS[i]);
            float bx = x + i * (seg + gap);
            c.drawRect(bx, y, bx + seg, y + barH, paint);
        }
        paint.setColor(look.muted);
        paint.setTextSize(base * 0.5f);
        paint.setTypeface(look.body.typeface);
        float labelY = y + barH + base * 0.78f;
        c.drawText("5", x, labelY, paint);
        c.drawText("20", x + (seg + gap) * 2, labelY, paint);
        c.drawText("35", x + (seg + gap) * 3, labelY, paint);
        c.drawText("50", x + (seg + gap) * 4, labelY, paint);
        c.drawText("65+", x + (seg + gap) * 5.8f, labelY, paint);

        y = labelY + base * 1.9f;
        if (cellsOn) {
            dot(c, x + base * 0.18f, y - base * 0.2f, base * 0.24f, 0xFFF97316);
            text(c, LibreWxr.cellsLabel(), x + base * 0.8f, y, base * 0.56f, look.text);
            y += row;
            paint.setColor(0xFFFBBF24);
            paint.setStrokeWidth(Math.max(1, 1.5f * u));
            paint.setStyle(Paint.Style.STROKE);
            c.drawLine(x + base * 0.65f, y - base * 0.2f, x + base * 1.5f, y - base * 0.2f, paint);
            path.reset();
            path.moveTo(x + base * 1.55f, y - base * 0.2f);
            path.lineTo(x + base * 1.25f, y - base * 0.42f);
            path.lineTo(x + base * 1.25f, y + base * 0.02f);
            path.close();
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(0xFFFBBF24);
            c.drawPath(path, paint);
            text(c, LibreWxr.motionLabel(), x + base * 1.9f, y, base * 0.5f, look.muted);
            y += row;
        }
        if (lightningOn) {
            dot(c, x + base * 0.18f, y - base * 0.2f, base * 0.2f, 0xFFFFD166);
            text(c, LibreWxr.lightningLabel(), x + base * 0.8f, y, base * 0.5f, look.muted);
            y += row;
        }
        if (config.alerts() && alert != null) {
            dot(c, x + base * 0.18f, y - base * 0.2f, base * 0.18f, 0xFFF59E0B);
            text(c, fit(paint, "NWS · " + alert, panelW - base * 2.0f),
                    x + base * 0.8f, y, base * 0.5f, 0xFFFBBF24);
        }

        paint.setTypeface(look.body.typeface);
        paint.setTextSize(base * 0.48f);
        paint.setColor(look.muted);
        c.drawText("Measured velocity: IEM N0S", left + base * 1.1f, top + panelH - base * 0.7f, paint);
    }

    private void drawTimeline(Canvas c, float w, float h, float pad, float base, float u) {
        if (meta == null || meta.frames.isEmpty()) return;
        float left = pad, right = w - pad;
        float y = h - base * 4.45f;
        paint.setColor(0x66FFFFFF);
        paint.setStrokeWidth(Math.max(1, u));
        c.drawLine(left, y, right, y, paint);

        int n = meta.frames.size();
        int current = Math.max(0, Math.min(index, n - 1));
        for (int i = 0; i < n; i++) {
            float x = n == 1 ? (left + right) / 2f : left + (right - left) * i / (float) (n - 1);
            boolean nowcast = meta.frames.get(i).nowcast;
            boolean selected = i == current;
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(selected ? look.accent : nowcast ? 0xFF7DD3FC : 0x99FFFFFF);
            c.drawCircle(x, y, selected ? base * 0.34f : base * 0.16f, paint);
            if (selected) {
                paint.setStyle(Paint.Style.STROKE);
                paint.setStrokeWidth(Math.max(1, 1.5f * u));
                paint.setColor((look.accent & 0x00FFFFFF) | 0x66000000);
                c.drawCircle(x, y, base * 0.7f, paint);
                paint.setStyle(Paint.Style.FILL);
            }
        }

        LibreWxr.Frame frame = meta.frame(current);
        paint.setTypeface(Typeface.create(look.label.typeface, Typeface.BOLD));
        paint.setTextSize(base * 0.72f);
        paint.setColor(look.text);
        String when = RadarCanvas.clock(ctx, frame.timeMs());
        String tag = frame.nowcast ? LibreWxr.nowcastLabel(meta, current) : "OBSERVED";
        c.drawText(fit(paint, when + " · " + tag, (right - left) * 0.55f), left, y - base * 0.65f, paint);

        paint.setTypeface(look.body.typeface);
        paint.setTextSize(base * 0.56f);
        paint.setColor(look.muted);
        String counter = "FRAME " + (current + 1) + "/" + n + (playing ? " · PLAYING" : " · PAUSED");
        paint.setTextAlign(Paint.Align.RIGHT);
        c.drawText(counter, right, y - base * 0.65f, paint);
        paint.setTextAlign(Paint.Align.LEFT);

        if (stale && !staleNote.isEmpty()) {
            paint.setColor(0xFFFBBF24);
            paint.setTextAlign(Paint.Align.RIGHT);
            c.drawText(fit(paint, "STALE · " + staleNote, (right - left) * 0.6f), right, y + base * 1.25f, paint);
            paint.setTextAlign(Paint.Align.LEFT);
        }
    }

    private void drawStatus(Canvas c, float w, float h, float pad, float base, float u) {
        if (error != null && !error.isEmpty()) {
            String text = "\u26A0 " + error;
            paint.setTypeface(Typeface.create(look.label.typeface, Typeface.BOLD));
            paint.setTextSize(base * 0.64f);
            float tw = Math.min(w - pad * 2, paint.measureText(text) + base * 2.4f);
            float left = (w - tw) / 2f, top = base * 5.2f;
            RectF panel = new RectF(left, top, left + tw, top + base * 2.2f);
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(0xE61A1206);
            c.drawRoundRect(panel, base * 0.5f, base * 0.5f, paint);
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(Math.max(1, u));
            paint.setColor(0xCCF59E0B);
            c.drawRoundRect(panel, base * 0.5f, base * 0.5f, paint);
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(0xFFFBBF24);
            c.drawText(fit(paint, text, tw - base * 1.4f), left + base * 0.7f, top + base * 1.45f, paint);
        }

        paint.setTypeface(look.body.typeface);
        paint.setTextSize(base * 0.52f);
        paint.setColor(look.muted);
        String hint = "TOOLBAR: ARROWS + OK   MAP: ARROWS PAN   CH ± ZOOM   MENU MODE   BACK CLOSE";
        c.drawText(fit(paint, hint, w * 0.62f), pad, h - base * 1.15f, paint);

        paint.setTextSize(Math.max(7 * u, base * 0.44f));
        paint.setTextAlign(Paint.Align.RIGHT);
        c.drawText(fit(paint, LibreWxr.attribution(), w - pad), w - pad, h - base * 0.38f, paint);
        paint.setTextAlign(Paint.Align.LEFT);
    }

    private void dot(Canvas c, float x, float y, float r, int color) {
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(color);
        c.drawCircle(x, y, r, paint);
    }

    private void text(Canvas c, String value, float x, float y, float size, int color) {
        paint.setStyle(Paint.Style.FILL);
        paint.setTypeface(look.body.typeface);
        paint.setTextSize(size);
        paint.setColor(color);
        c.drawText(value, x, y, paint);
    }

    private static String fit(Paint p, String value, float maxWidth) {
        if (value == null) return "";
        if (maxWidth <= 0 || p.measureText(value) <= maxWidth) return value;
        float ellipsis = p.measureText("…");
        int end = value.length();
        while (end > 0 && p.measureText(value, 0, end) + ellipsis > maxWidth) end--;
        return value.substring(0, Math.max(1, end)).trim() + "…";
    }

    static String dbzLegendValue(int i) {
        return String.format(Locale.US, "%d", i);
    }
}
