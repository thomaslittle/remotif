package com.gathin.tvhome.design.widgets;

import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.os.SystemClock;
import android.view.View;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DesignWidget;
import com.gathin.tvhome.design.Style;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

/**
 * {@code hardware}: bounded computer readings delivered by the open Remotif desktop
 * ({@code Settings.Global remotif_hardware}). The TV never probes its own hardware, reads a
 * command, or fills a missing sensor with zero. The card draws two restrained grouped charts
 * (temperature and utilization) plus a RAM bar, each on a fixed true scale; presentation, order
 * and visibility come from the widget's plain design props and are editable in the Designer/MCP.
 */
final class HardwareWidget extends TickingWidget {
    private static final String SETTING = "remotif_hardware";
    private static final int MAX_BYTES = 32768;
    private static final int MAX_READINGS = 5;
    private static final int MAX_HISTORY = 120;
    private static final int MAX_ANIMATION_MS = 2000;

    static DesignWidget create(WidgetNode node, Style style, DesignContext ctx) {
        return new HardwareWidget(node, style, ctx);
    }

    private final HardwareView view;

    private HardwareWidget(WidgetNode node, Style style, DesignContext ctx) {
        super(ctx, style);
        String chartStyle = style.prop("chartStyle", "filled");
        String grouping = style.prop("grouping", "pairs");
        String temperatureScale = style.prop("temperatureScale", "standard");
        boolean showGrid = style.prop("showGrid", true);
        int animationMs = Math.max(0, Math.min(MAX_ANIMATION_MS, style.prop("animationMs", 450)));
        view = new HardwareView(ctx, style, chartStyle, grouping, temperatureScale, showGrid,
                animationMs);
        tick();
    }

    @Override
    public View view() {
        return view;
    }

    @Override
    protected Rate rate() {
        return Rate.SECOND;
    }

    @Override
    protected void tick() {
        view.apply(ctx.globalSetting(SETTING, MAX_BYTES));
    }

    private static final class Point {
        final long at;
        final double value;

        Point(long at, double value) {
            this.at = at;
            this.value = value;
        }
    }

    private static final class Reading {
        final String key, label, unit, state, severity, error;
        final double value;
        final boolean hasValue;
        final int color;
        final List<Point> history = new ArrayList<>();

        Reading(String key, String label, String unit, String state, String severity, String error,
                double value, boolean hasValue, int color) {
            this.key = key;
            this.label = label;
            this.unit = unit;
            this.state = state;
            this.severity = severity;
            this.error = error;
            this.value = value;
            this.hasValue = hasValue;
            this.color = color;
        }

        boolean live() {
            return hasValue && ("fresh".equals(state) || "stale".equals(state));
        }

        boolean stale() {
            return "stale".equals(state);
        }

        String stateLabel() {
            return switch (state) {
                case "fresh" -> "";
                case "stale" -> "STALE";
                case "permission_denied" -> "DENIED";
                case "unsupported" -> "UNSUPPORTED";
                default -> "N/A";
            };
        }

        String shortLabel() {
            if (key.startsWith("cpu")) return "CPU";
            if (key.startsWith("gpu")) return "GPU";
            return "RAM";
        }
    }

    private static final class Snapshot {
        String state = "unavailable";
        long checkedAt;
        final List<Reading> readings = new ArrayList<>();

        static Snapshot parse(String raw) {
            Snapshot snapshot = new Snapshot();
            if (raw == null || raw.isEmpty() || raw.length() > MAX_BYTES) return snapshot;
            try {
                JsonObject root = JsonParser.parseString(raw).getAsJsonObject();
                if (root.has("schemaVersion") && root.get("schemaVersion").getAsInt() != 1) return snapshot;
                snapshot.state = text(root, "state", "unavailable");
                JsonElement checked = root.get("checkedAt");
                if (checked != null && checked.isJsonPrimitive() && checked.getAsJsonPrimitive().isNumber()) {
                    snapshot.checkedAt = checked.getAsLong();
                }
                JsonArray items = root.getAsJsonArray("readings");
                if (items == null) return snapshot;
                for (JsonElement item : items) {
                    if (snapshot.readings.size() >= MAX_READINGS || !item.isJsonObject()) break;
                    JsonObject reading = item.getAsJsonObject();
                    String key = text(reading, "key", "");
                    if (key.isEmpty()) continue;
                    String state = text(reading, "state", "unavailable");
                    JsonElement rawValue = reading.get("value");
                    boolean hasValue = rawValue != null && rawValue.isJsonPrimitive()
                            && rawValue.getAsJsonPrimitive().isNumber()
                            && ("fresh".equals(state) || "stale".equals(state));
                    double value = hasValue ? rawValue.getAsDouble() : 0;
                    Reading parsed = new Reading(key, text(reading, "label", key),
                            text(reading, "unit", "percent"), state,
                            text(reading, "severity", "unknown"),
                            text(reading, "error", ""), value, hasValue,
                            color(text(reading, "color", ""), 0));
                    JsonArray history = reading.getAsJsonArray("history");
                    if (history != null) {
                        for (JsonElement point : history) {
                            if (parsed.history.size() >= MAX_HISTORY) break;
                            if (!point.isJsonObject()) continue;
                            JsonObject sample = point.getAsJsonObject();
                            JsonElement at = sample.get("at");
                            JsonElement sampleValue = sample.get("value");
                            if (at == null || !at.isJsonPrimitive()
                                    || !at.getAsJsonPrimitive().isNumber()
                                    || sampleValue == null || !sampleValue.isJsonPrimitive()
                                    || !sampleValue.getAsJsonPrimitive().isNumber()) {
                                continue;
                            }
                            long when = at.getAsLong();
                            if (when <= 0) continue;
                            parsed.history.add(new Point(when, sampleValue.getAsDouble()));
                        }
                    }
                    snapshot.readings.add(parsed);
                }
            } catch (RuntimeException ignored) {
                // A malformed external snapshot is an explicit unavailable state, not zero data.
                snapshot.readings.clear();
                snapshot.state = "unavailable";
            }
            return snapshot;
        }

        private static String text(JsonObject object, String key, String fallback) {
            JsonElement value = object.get(key);
            if (value == null || !value.isJsonPrimitive()) return fallback;
            try {
                return value.getAsString();
            } catch (RuntimeException error) {
                return fallback;
            }
        }

        private static int color(String value, int fallback) {
            if (value == null || value.length() != 7 || value.charAt(0) != '#') return fallback;
            try {
                return 0xFF000000 | Integer.parseInt(value.substring(1), 16);
            } catch (NumberFormatException error) {
                return fallback;
            }
        }
    }

    private static final class HardwareView extends View {
        private final DesignContext ctx;
        private final Style style;
        private final String chartStyle;
        private final String grouping;
        private final String temperatureScale;
        private final boolean showGrid;
        private final int animationMs;
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint line = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final DesignContext.Font numberFont;
        private final Path path = new Path();
        private final RectF rect = new RectF();
        private final Map<String, Float> shown = new HashMap<>();
        private final int mint;
        private final int sand;
        private Snapshot snapshot = new Snapshot();
        private long animStart;
        private boolean animating;

        HardwareView(DesignContext ctx, Style style, String chartStyle, String grouping,
                     String temperatureScale, boolean showGrid, int animationMs) {
            super(ctx.android());
            this.ctx = ctx;
            this.style = style;
            this.chartStyle = "bars".equals(chartStyle) ? "bars" : "filled";
            this.grouping = "metrics".equals(grouping) ? "metrics" : "pairs";
            this.temperatureScale = temperatureScale;
            this.showGrid = showGrid;
            this.animationMs = animationMs;
            this.numberFont = style.font;
            this.mint = ctx.color("mint", style.accent);
            this.sand = ctx.color("sand", 0xFFE3C690);
            line.setStyle(Paint.Style.STROKE);
            line.setStrokeCap(Paint.Cap.ROUND);
            line.setStrokeJoin(Paint.Join.ROUND);
            fill.setStyle(Paint.Style.FILL);
        }

        void apply(String raw) {
            long now = SystemClock.uptimeMillis();
            for (Reading reading : snapshot.readings) {
                if (reading.live()) {
                    shown.put(reading.key, displayedValue(reading, now));
                }
            }
            snapshot = Snapshot.parse(raw);
            for (Reading reading : snapshot.readings) {
                if (reading.live() && !shown.containsKey(reading.key)) {
                    shown.put(reading.key, (float) reading.value);
                }
            }
            shown.keySet().removeIf(key -> snapshot.readings.stream()
                    .noneMatch(reading -> reading.key.equals(key) && reading.live()));
            animStart = now;
            animating = animationMs > 0;
            String summary = snapshot.readings.isEmpty() ? "Computer stats unavailable"
                    : "Computer stats, " + snapshot.state + ", " + snapshot.readings.size()
                    + " readings";
            setContentDescription(summary);
            invalidate();
        }

        @Override
        protected void onDraw(Canvas canvas) {
            float width = getWidth(), height = getHeight(), unit = ctx.px(1);
            if (width <= 0 || height <= 0) return;
            if (snapshot.readings.isEmpty()) {
                text(canvas, "COMPUTER", style.font2, style.muted, 10 * unit, 0, 12 * unit);
                text(canvas, snapshot.state.equals("unavailable") ? "Waiting for the desktop…" : "No readings",
                        style.font, style.color, 16 * unit, 0, 34 * unit);
                return;
            }
            if ("metrics".equals(grouping)) {
                drawMetricCharts(canvas, width, height, unit);
            } else {
                drawPairedCharts(canvas, width, height, unit);
            }
            if (animating) {
                long now = SystemClock.uptimeMillis();
                if (now - animStart < animationMs) postInvalidateOnAnimation();
                else animating = false;
            }
        }

        private void drawPairedCharts(Canvas canvas, float width, float height, float unit) {
            List<Reading> temperatures = new ArrayList<>();
            List<Reading> utilization = new ArrayList<>();
            Reading ram = null;
            List<Reading> other = new ArrayList<>();
            for (Reading reading : snapshot.readings) {
                if (reading.key.endsWith("_temp")) temperatures.add(reading);
                else if (reading.key.endsWith("_util")) utilization.add(reading);
                else if ("ram_usage".equals(reading.key)) ram = reading;
                else other.add(reading);
            }
            List<Chart> charts = new ArrayList<>();
            if (!temperatures.isEmpty()) charts.add(new Chart("TEMPERATURE", temperatures, true));
            if (!utilization.isEmpty()) charts.add(new Chart("UTILIZATION", utilization, false));
            for (Reading reading : other) {
                charts.add(new Chart(reading.label.toUpperCase(Locale.US), List.of(reading), false));
            }
            if (charts.isEmpty()) {
                drawEmptyCharts(canvas, width, height, unit, ram);
                return;
            }
            float gap = Math.max(2 * unit, height * 0.015f);
            float ramHeight = ram != null ? Math.max(24 * unit, Math.min(48 * unit, height * 0.24f)) : 0;
            float bottom = height - (ramHeight > 0 ? ramHeight + gap : 0);
            float chartHeight = (bottom - gap * (charts.size() - 1)) / charts.size();
            for (int index = 0; index < charts.size(); index++) {
                Chart chart = charts.get(index);
                drawChart(canvas, chart, 0, index * (chartHeight + gap), width, chartHeight, unit);
            }
            if (ram != null) {
                drawRam(canvas, ram, 0, height - ramHeight, width, ramHeight, unit);
            }
        }

        private void drawEmptyCharts(Canvas canvas, float width, float height, float unit, Reading ram) {
            if (ram != null) {
                drawRam(canvas, ram, 0, 0, width, height, unit);
            } else {
                text(canvas, "NO READINGS", style.font2, style.muted, 11 * unit, 0, 14 * unit);
            }
        }

        private void drawMetricCharts(Canvas canvas, float width, float height, float unit) {
            int count = Math.max(1, snapshot.readings.size());
            float gap = Math.max(1.5f * unit, height * 0.01f);
            float rowHeight = (height - gap * (count - 1)) / count;
            for (int index = 0; index < count; index++) {
                Reading reading = snapshot.readings.get(index);
                float y = index * (rowHeight + gap);
                if ("ram_usage".equals(reading.key)) {
                    drawRam(canvas, reading, 0, y, width, rowHeight, unit);
                } else {
                    drawChart(canvas, new Chart(reading.label.toUpperCase(Locale.US),
                            List.of(reading), reading.key.endsWith("_temp")), 0, y, width, rowHeight,
                            unit);
                }
            }
        }

        private static final class Chart {
            final String title;
            final List<Reading> readings;
            final boolean temperature;

            Chart(String title, List<Reading> readings, boolean temperature) {
                this.title = title;
                this.readings = readings;
                this.temperature = temperature;
            }
        }

        private void drawChart(Canvas canvas, Chart chart, float x, float y, float width,
                               float height, float unit) {
            if (height < 8 * unit) return;
            float labelSize = Math.min(Math.max(10 * unit, style.font2.sizePx),
                    Math.max(10 * unit, height * 0.34f));
            float valueSize = Math.min(Math.max(12 * unit, style.font.sizePx),
                    Math.max(12 * unit, height * 0.55f));
            float titleHeight = Math.max(labelSize * 1.2f, valueSize * 1.1f);
            text(canvas, chart.title, style.font2, style.muted, labelSize, x, y + labelSize,
                    Paint.Align.LEFT);
            drawLegend(canvas, chart, x, y, width, valueSize, unit);

            float plotTop = y + titleHeight;
            float plotBottom = y + height - 1 * unit;
            if (plotBottom <= plotTop) return;
            float plotRight = width - 24 * unit;
            if (plotRight < width * 0.5f) plotRight = width;
            float plotLeft = x;

            String chartUnit = chart.temperature ? chartUnit(chart.readings) : "percent";
            double min = 0, max = 100;
            if (chart.temperature) {
                double[] bounds = temperatureBounds(chartUnit);
                min = bounds[0];
                max = bounds[1];
            }
            if (showGrid) drawGrid(canvas, plotLeft, plotTop, plotRight, plotBottom, min, max, unit);
            drawScale(canvas, chart, plotLeft, plotTop, plotRight, plotBottom, chartUnit, min, max,
                    labelSize, unit);

            if ("bars".equals(chartStyle)) {
                drawBars(canvas, chart, plotLeft, plotTop, plotRight, plotBottom, chartUnit, min, max,
                        unit);
            } else {
                drawFilled(canvas, chart, plotLeft, plotTop, plotRight, plotBottom, chartUnit, min,
                        max, unit);
            }
        }

        private void drawLegend(Canvas canvas, Chart chart, float x, float y, float width,
                                float size, float unit) {
            float gap = 8 * unit;
            float dot = size * 0.45f;
            List<String> labels = new ArrayList<>();
            for (Reading reading : chart.readings) {
                labels.add(reading.shortLabel() + " " + readingValue(reading));
            }
            float total = legendWidth(labels, size, gap, dot);
            float available = Math.max(1, width - x);
            if (total > available) {
                size = Math.max(8 * unit, size * available / total);
                dot = size * 0.45f;
                total = legendWidth(labels, size, gap, dot);
            }
            float cursor = Math.max(x, width - total + gap * 0.5f);
            float baseline = y + size;
            for (int index = 0; index < chart.readings.size(); index++) {
                Reading reading = chart.readings.get(index);
                int color = seriesColor(reading);
                paint.setStyle(Paint.Style.FILL);
                paint.setColor(withAlpha(color, reading.live() ? 230 : 90));
                canvas.drawCircle(cursor, baseline - size * 0.32f, Math.max(1.2f, size * 0.13f),
                        paint);
                float labelX = cursor + dot;
                text(canvas, labels.get(index), numberFont, reading.live() ? severityInk(reading)
                        : style.muted, size, labelX, baseline, Paint.Align.LEFT);
                cursor += dot + width(labels.get(index), numberFont, size) + gap;
            }
        }

        private float legendWidth(List<String> labels, float size, float gap, float dot) {
            float total = 0;
            for (String label : labels) {
                total += dot + width(label, numberFont, size) + gap;
            }
            return total;
        }

        private void drawGrid(Canvas canvas, float left, float top, float right, float bottom,
                              double min, double max, float unit) {
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(Math.max(1f, 1 * unit));
            for (int index = 0; index <= 2; index++) {
                float y = bottom - (bottom - top) * index / 2f;
                paint.setColor(withAlpha(style.muted, index == 0 ? 46 : 24));
                canvas.drawLine(left, y, right, y, paint);
            }
            paint.setStyle(Paint.Style.FILL);
        }

        private void drawScale(Canvas canvas, Chart chart, float left, float top, float right,
                               float bottom, String chartUnit, double min, double max, float size,
                               float unit) {
            if (right >= getWidth()) return;
            float scaleSize = Math.max(7 * unit, Math.min(9 * unit, size * 0.78f));
            String high = scaleNumber(max) + symbol(chartUnit);
            String low = scaleNumber(min) + symbol(chartUnit);
            text(canvas, high, numberFont, withAlpha(style.muted, 170), scaleSize, getWidth(),
                    top + scaleSize, Paint.Align.RIGHT);
            text(canvas, low, numberFont, withAlpha(style.muted, 170), scaleSize, getWidth(),
                    bottom - 1 * unit, Paint.Align.RIGHT);
        }

        private void drawFilled(Canvas canvas, Chart chart, float left, float top, float right,
                                float bottom, String chartUnit, double min, double max, float unit) {
            for (Reading reading : chart.readings) {
                if (!reading.live() || reading.history.isEmpty()) {
                    drawPoint(canvas, reading, right, top, bottom, chartUnit, min, max, unit);
                    continue;
                }
                List<Point> points = reading.history;
                long first = points.get(0).at;
                long last = points.get(points.size() - 1).at;
                int color = seriesColor(reading);
                path.rewind();
                float firstX = left;
                float lastX = right;
                boolean started = false;
                float previousX = left;
                float previousY = bottom;
                int count = points.size();
                for (int index = 0; index < count; index++) {
                    Point point = points.get(index);
                    float px = count == 1 ? right
                            : left + (right - left) * (last == first ? index / (float) (count - 1)
                            : (point.at - first) / (float) (last - first));
                    double raw = index == count - 1 ? displayedValue(reading, SystemClock.uptimeMillis())
                            : point.value;
                    float py = plotY(chartValue(reading, raw, chartUnit), min, max, top, bottom);
                    if (!started) {
                        path.moveTo(px, bottom);
                        path.lineTo(px, py);
                        firstX = px;
                        started = true;
                    } else {
                        path.lineTo(px, py);
                    }
                    previousX = px;
                    previousY = py;
                }
                if (started) {
                    path.lineTo(previousX, bottom);
                    path.close();
                    fill.setColor(withAlpha(color, 42));
                    canvas.drawPath(path, fill);
                    path.rewind();
                    started = false;
                    for (int index = 0; index < count; index++) {
                        Point point = points.get(index);
                        float px = count == 1 ? right
                                : left + (right - left) * (last == first ? index / (float) (count - 1)
                                : (point.at - first) / (float) (last - first));
                        double raw = index == count - 1 ? displayedValue(reading, SystemClock.uptimeMillis())
                                : point.value;
                        float py = plotY(chartValue(reading, raw, chartUnit), min, max, top, bottom);
                        if (!started) {
                            path.moveTo(px, py);
                            started = true;
                        } else {
                            path.lineTo(px, py);
                        }
                    }
                    line.setColor(withAlpha(color, 225));
                    line.setStrokeWidth(Math.max(1.2f, 1.6f * unit));
                    canvas.drawPath(path, line);
                }
                if (count == 1) {
                    paint.setStyle(Paint.Style.FILL);
                    paint.setColor(color);
                    canvas.drawCircle(firstX, previousY, Math.max(1.8f, 2 * unit), paint);
                }
            }
        }

        private void drawPoint(Canvas canvas, Reading reading, float right, float top, float bottom,
                               String chartUnit, double min, double max, float unit) {
            if (!reading.live()) return;
            float y = plotY(chartValue(reading, displayedValue(reading, SystemClock.uptimeMillis()),
                    chartUnit), min, max, top, bottom);
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(withAlpha(seriesColor(reading), 220));
            canvas.drawCircle(right, y, Math.max(1.8f, 2 * unit), paint);
        }

        private void drawBars(Canvas canvas, Chart chart, float left, float top, float right,
                              float bottom, String chartUnit, double min, double max, float unit) {
            int series = chart.readings.size();
            if (series == 0) return;
            int samples = 0;
            for (Reading reading : chart.readings) samples = Math.max(samples, reading.history.size());
            if (samples == 0) {
                for (Reading reading : chart.readings) {
                    drawPoint(canvas, reading, right, top, bottom, chartUnit, min, max, unit);
                }
                return;
            }
            float slot = (right - left) / Math.max(1, samples);
            float barWidth = Math.max(1f, Math.min(slot * 0.34f, 5 * unit));
            long first = Long.MAX_VALUE;
            long last = Long.MIN_VALUE;
            for (Reading reading : chart.readings) {
                if (!reading.history.isEmpty()) {
                    first = Math.min(first, reading.history.get(0).at);
                    last = Math.max(last, reading.history.get(reading.history.size() - 1).at);
                }
            }
            for (int index = 0; index < samples; index++) {
                for (int s = 0; s < series; s++) {
                    Reading reading = chart.readings.get(s);
                    if (!reading.live() || index >= reading.history.size()) continue;
                    Point point = reading.history.get(index);
                    float px = left + slot * (index + 0.5f);
                    double raw = index == reading.history.size() - 1 && point.at == last
                            ? displayedValue(reading, SystemClock.uptimeMillis())
                            : point.value;
                    float y = plotY(chartValue(reading, raw, chartUnit), min, max, top, bottom);
                    float offset = (s - (series - 1) / 2f) * (barWidth + 1 * unit);
                    paint.setStyle(Paint.Style.FILL);
                    paint.setColor(withAlpha(seriesColor(reading), 200));
                    rect.set(px + offset - barWidth / 2f, y, px + offset + barWidth / 2f, bottom);
                    canvas.drawRect(rect, paint);
                }
            }
        }

        private void drawRam(Canvas canvas, Reading reading, float x, float y, float width,
                             float height, float unit) {
            float labelSize = Math.min(Math.max(10 * unit, style.font2.sizePx),
                    Math.max(10 * unit, height * 0.58f));
            float size = Math.min(Math.max(12 * unit, style.font.sizePx),
                    Math.max(12 * unit, height * 0.9f));
            float baseline = y + height * 0.5f + size * 0.36f;
            text(canvas, "RAM", style.font2, style.muted, labelSize, x, baseline, Paint.Align.LEFT);
            String value = reading.live() ? number(reading.value) + symbol(reading.unit)
                    : reading.stateLabel();
            text(canvas, value, numberFont, reading.live() ? severityInk(reading) : style.accent,
                    size, width, baseline, Paint.Align.RIGHT);
            float labelWidth = width("RAM", style.font2, labelSize) + 8 * unit;
            float valueWidth = width(value, numberFont, size) + 8 * unit;
            float trackLeft = x + labelWidth;
            float trackRight = width - valueWidth;
            if (trackRight <= trackLeft) return;
            float thickness = Math.max(3 * unit, Math.min(6 * unit, height * 0.28f));
            float trackTop = y + (height - thickness) / 2f;
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(withAlpha(style.muted, 32));
            rect.set(trackLeft, trackTop, trackRight, trackTop + thickness);
            canvas.drawRoundRect(rect, thickness / 2f, thickness / 2f, paint);
            if (!reading.live()) return;
            double current = displayedValue(reading, SystemClock.uptimeMillis());
            float fraction = (float) Math.max(0, Math.min(1, current / 100.0));
            if (fraction <= 0) return;
            paint.setColor(withAlpha(seriesColor(reading), 220));
            rect.set(trackLeft, trackTop, trackLeft + (trackRight - trackLeft) * fraction,
                    trackTop + thickness);
            canvas.drawRoundRect(rect, thickness / 2f, thickness / 2f, paint);
        }

        private float plotY(double value, double min, double max, float top, float bottom) {
            if (max <= min) return bottom;
            double fraction = (value - min) / (max - min);
            return (float) (bottom - Math.max(0, Math.min(1, fraction)) * (bottom - top));
        }

        private double chartValue(Reading reading, double value, String chartUnit) {
            if (!reading.key.endsWith("_temp")) return value;
            double celsius = "fahrenheit".equals(reading.unit) ? (value - 32.0) * 5.0 / 9.0 : value;
            return "fahrenheit".equals(chartUnit) ? celsius * 9.0 / 5.0 + 32.0 : celsius;
        }

        private String chartUnit(List<Reading> readings) {
            for (Reading reading : readings) {
                if ("fahrenheit".equals(reading.unit)) return "fahrenheit";
                if ("celsius".equals(reading.unit)) return "celsius";
            }
            return "celsius";
        }

        private double[] temperatureBounds(String unit) {
            double low, high;
            switch (temperatureScale) {
                case "wide" -> {
                    low = 0;
                    high = 120;
                }
                case "narrow" -> {
                    low = 40;
                    high = 90;
                }
                default -> {
                    low = 20;
                    high = 100;
                }
            }
            if ("fahrenheit".equals(unit)) {
                low = low * 9.0 / 5.0 + 32.0;
                high = high * 9.0 / 5.0 + 32.0;
            }
            return new double[]{low, high};
        }

        private float displayedValue(Reading reading, long now) {
            float target = (float) reading.value;
            Float start = shown.get(reading.key);
            if (start == null || animationMs <= 0) return target;
            float fraction = Math.min(1f, Math.max(0f, (now - animStart) / (float) animationMs));
            if (fraction >= 1f) return target;
            float eased = fraction * fraction * (3f - 2f * fraction);
            return start + (target - start) * eased;
        }

        private int seriesColor(Reading reading) {
            if (reading.color != 0) return reading.color;
            if (reading.key.startsWith("cpu")) return mint;
            if (reading.key.startsWith("gpu")) return sand;
            return style.accent;
        }

        private int severityInk(Reading reading) {
            if (!reading.hasValue) return style.muted;
            if ("critical".equals(reading.severity)) return 0xFFFF6B6B;
            if ("warning".equals(reading.severity)) return style.accent;
            return reading.color != 0 ? reading.color : style.color;
        }

        private String readingValue(Reading reading) {
            return reading.live() ? number(reading.value) + symbol(reading.unit)
                    : reading.stateLabel();
        }

        private String symbol(String unit) {
            return switch (unit) {
                case "celsius" -> "°C";
                case "fahrenheit" -> "°F";
                default -> "%";
            };
        }

        private String scaleNumber(double value) {
            return String.format(Locale.US, "%.0f", value);
        }

        private String number(double value) {
            return String.format(Locale.US, value < 10 && value != Math.rint(value) ? "%.1f" : "%.0f", value);
        }

        private void text(Canvas canvas, String value, DesignContext.Font font, int color, float size,
                          float x, float y) {
            text(canvas, value, font, color, size, x, y, Paint.Align.LEFT);
        }

        private void text(Canvas canvas, String value, DesignContext.Font font, int color, float size,
                          float x, float y, Paint.Align align) {
            paint.setStyle(Paint.Style.FILL);
            paint.setTypeface(font.typeface == null ? Typeface.DEFAULT : font.typeface);
            paint.setTextSize(size);
            paint.setLetterSpacing(font.tracking);
            paint.setColor(color);
            paint.setTextAlign(align);
            canvas.drawText(font.apply(value == null ? "" : value), x, y, paint);
        }

        private float width(String value, DesignContext.Font font, float size) {
            paint.setTypeface(font.typeface == null ? Typeface.DEFAULT : font.typeface);
            paint.setTextSize(size);
            paint.setLetterSpacing(font.tracking);
            return paint.measureText(font.apply(value == null ? "" : value));
        }
    }

    private static int withAlpha(int color, int alpha) {
        return (color & 0x00FFFFFF) | (Math.max(0, Math.min(255, alpha)) << 24);
    }
}
