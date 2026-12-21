package com.gathin.tvhome.design.widgets;

import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Typeface;
import android.view.View;

import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DetailLook;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.time.LocalDate;
import java.time.LocalDateTime;
import java.time.format.TextStyle;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * The Conditions detail window body (docs/designs.md "Detail windows"): now with feels-like, a
 * details grid (rain chance, wind, humidity, UV, pressure, sunrise, sunset, moon), a 24-hour strip
 * and a 7-day forecast, from one Open-Meteo request cached for ten minutes (single-flight through
 * the design network cache, so a widget refresh and a window opening never race). Everything is
 * drawn in one {@link #onDraw} from the design's fonts and colors; it is static after the data
 * arrives, so the transition animates a cached display list.
 */
public final class WeatherDetail extends View {
    private static final long MAX_AGE_MS = 10 * 60_000L;

    private final DesignContext ctx;
    private final DetailLook look;
    private final List<String> sections;
    private final String units;
    private final String placeName;
    private final boolean clock24;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint line = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path curve = new Path();
    private final List<WeatherGlyph> glyphs = new ArrayList<>();
    private Data data;
    private boolean failed;
    private Runnable closeFeed;
    private com.gathin.tvhome.core.feed.FeedStore.Snapshot snapshot;
    private long checkedAt,feedVersion;
    private boolean invalidFeed;
    private volatile boolean released;

    /** One parsed response. */
    static final class Data {
        double temp, feels, humidity, wind, windDir, gusts, pressure, uv, precip;
        int code;
        boolean day;
        final List<Hour> hours = new ArrayList<>();
        final List<DayRow> days = new ArrayList<>();
        String sunrise, sunset;
        long daylightMin = -1;
    }

    static final class Hour {
        LocalDateTime time;
        double temp, rain;
        int code;
        boolean day;
    }

    static final class DayRow {
        LocalDate date;
        int code;
        double high, low, rain, uvMax;
    }

    public WeatherDetail(DesignContext ctx, DetailLook look, List<String> sections) {
        super(ctx.android());
        this.ctx = ctx;
        this.look = look;
        this.sections = sections;
        DesignContext.Place place = ctx.place();
        this.units = place == null ? "celsius" : place.units;
        this.placeName = place == null ? "" : place.name;
        this.clock24 = android.text.format.DateFormat.is24HourFormat(ctx.android());
        line.setStyle(Paint.Style.STROKE);
        line.setStrokeCap(Paint.Cap.ROUND);
        line.setStrokeJoin(Paint.Join.ROUND);
        if (place == null) {
            failed = true;
            return;
        }
        String url = url(place.latitude, place.longitude, units);
        String key = key(place);
        closeFeed=ctx.observeFeed(url,MAX_AGE_MS,key,body->parse(body)!=null,next->{
            long version=++feedVersion;
            ctx.io().execute(()-> {
                Data result=parse(next.body);if(result!=null)warmIcons(ctx.android(),result);
                ctx.main().post(()-> {
                    if(released || version!=feedVersion)return;
                    snapshot=next;invalidFeed=result==null && next.body!=null;
                    if(result!=null){data=result;checkedAt=next.checkedAt;}
                    failed=data==null && (next.error!=null || invalidFeed);
                    buildGlyphs();invalidate();
                });
            });
        });
    }

    private static String key(DesignContext.Place place) {
        return String.format(Locale.ROOT, "openmeteo-detail-%.3f-%.3f-%s", place.latitude, place.longitude,
                "fahrenheit".equals(place.units) ? "f" : "c");
    }

    /** Warms the cache when a weather card gains focus, so opening it finds its data at once. */
    public static void prefetch(DesignContext ctx) {
        DesignContext.Place place = ctx.place();
        if (place == null) return;
        String url = url(place.latitude, place.longitude, place.units);
        String key = key(place);
        android.content.Context context = ctx.android();
        ctx.io().execute(() -> {
            Data d = parse(ctx.fetchFeed(url,MAX_AGE_MS,key,body->parse(body)!=null).body);
            if (d != null) warmIcons(context, d);
        });
    }

    /** Loads the icon animations off the main thread (Lottie caches them by asset) before drawing. */
    private static void warmIcons(android.content.Context context, Data d) {
        java.util.Set<String> seen = new java.util.HashSet<>();
        List<int[]> wanted = new ArrayList<>();
        wanted.add(new int[]{d.code, d.day ? 1 : 0});
        for (int i = 0; i < d.hours.size(); i += 3) wanted.add(new int[]{d.hours.get(i).code, d.hours.get(i).day ? 1 : 0});
        for (DayRow r : d.days) wanted.add(new int[]{r.code, 1});
        for (int[] w : wanted) {
            String name = WeatherGlyph.assetName(WeatherData.sky(w[0]), w[1] == 1, w[0]);
            if (!seen.add(name)) continue;
            try {
                com.airbnb.lottie.LottieCompositionFactory.fromAssetSync(context, "weather-icons/meteocons-fill/" + name + ".json");
            } catch (RuntimeException ignored) {
            }
        }
    }

    /** Current, 24 hourly and 7 daily values in one request; °F with mph/inch, °C with km/h/mm. */
    static String url(double lat, double lon, String units) {
        boolean f = "fahrenheit".equals(units);
        return String.format(Locale.ROOT, "https://api.open-meteo.com/v1/forecast?latitude=%.4f&longitude=%.4f"
                        + "&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,is_day,"
                        + "wind_speed_10m,wind_direction_10m,wind_gusts_10m,pressure_msl,uv_index,precipitation"
                        + "&hourly=temperature_2m,weather_code,precipitation_probability,is_day"
                        + "&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,"
                        + "sunrise,sunset,uv_index_max"
                        + "&temperature_unit=%s&wind_speed_unit=%s&precipitation_unit=%s"
                        + "&timezone=auto&forecast_days=7&forecast_hours=24",
                lat, lon, f ? "fahrenheit" : "celsius", f ? "mph" : "kmh", f ? "inch" : "mm");
    }

    static Data parse(String body) {
        if (body == null || body.isEmpty()) return null;
        try {
            JsonObject root = JsonParser.parseString(body).getAsJsonObject();
            JsonObject c = root.getAsJsonObject("current");
            if (c == null) return null;
            Data d = new Data();
            d.temp = num(c, "temperature_2m");
            d.feels = num(c, "apparent_temperature");
            d.humidity = num(c, "relative_humidity_2m");
            d.code = (int) num(c, "weather_code");
            d.day = num(c, "is_day") != 0;
            d.wind = num(c, "wind_speed_10m");
            d.windDir = num(c, "wind_direction_10m");
            d.gusts = num(c, "wind_gusts_10m");
            d.pressure = num(c, "pressure_msl");
            d.uv = num(c, "uv_index");
            d.precip = num(c, "precipitation");
            JsonObject h = root.getAsJsonObject("hourly");
            if (h != null) {
                JsonArray time = h.getAsJsonArray("time");
                for (int i = 0; time != null && i < time.size() && i < 24; i++) {
                    Hour hr = new Hour();
                    hr.time = LocalDateTime.parse(time.get(i).getAsString());
                    hr.temp = at(h, "temperature_2m", i);
                    hr.code = (int) at(h, "weather_code", i);
                    hr.rain = at(h, "precipitation_probability", i);
                    hr.day = at(h, "is_day", i) != 0;
                    if (!Double.isNaN(hr.temp)) d.hours.add(hr);
                }
            }
            JsonObject dl = root.getAsJsonObject("daily");
            if (dl != null) {
                JsonArray time = dl.getAsJsonArray("time");
                for (int i = 0; time != null && i < time.size() && i < 7; i++) {
                    DayRow r = new DayRow();
                    r.date = LocalDate.parse(time.get(i).getAsString());
                    r.code = (int) at(dl, "weather_code", i);
                    r.high = at(dl, "temperature_2m_max", i);
                    r.low = at(dl, "temperature_2m_min", i);
                    r.rain = at(dl, "precipitation_probability_max", i);
                    r.uvMax = at(dl, "uv_index_max", i);
                    if (!Double.isNaN(r.high) && !Double.isNaN(r.low)) d.days.add(r);
                }
                JsonArray rise = dl.getAsJsonArray("sunrise"), set = dl.getAsJsonArray("sunset");
                if (rise != null && set != null && rise.size() > 0 && set.size() > 0
                        && !rise.get(0).isJsonNull() && !set.get(0).isJsonNull()) {
                    LocalDateTime r0 = LocalDateTime.parse(rise.get(0).getAsString());
                    LocalDateTime s0 = LocalDateTime.parse(set.get(0).getAsString());
                    d.sunrise = r0.toString();
                    d.sunset = s0.toString();
                    d.daylightMin = java.time.Duration.between(r0, s0).toMinutes();
                }
            }
            if (Double.isNaN(d.temp)) return null;
            return d;
        } catch (RuntimeException e) {
            return null;
        }
    }

    /** Stops icon animations and ignores a late response; the window is going away. */
    public void release() {
        released = true;
        if(closeFeed!=null){closeFeed.run();closeFeed=null;}
        for (WeatherGlyph g : glyphs) g.stop();
        glyphs.clear();
    }

    private WeatherGlyph nowGlyph;
    private final List<WeatherGlyph> hourGlyphs = new ArrayList<>(), dayGlyphs = new ArrayList<>();

    private void buildGlyphs() {
        if (data == null) return;
        float u = look.unit;
        nowGlyph = glyph(data.code, data.day, 120 * u);
        for (int i = 0; i < data.hours.size(); i += 3) {
            Hour h = data.hours.get(i);
            hourGlyphs.add(glyph(h.code, h.day, 34 * u));
        }
        for (DayRow r : data.days) dayGlyphs.add(glyph(r.code, true, 54 * u));
    }

    private WeatherGlyph glyph(int code, boolean day, float size) {
        WeatherData.Sky sky = WeatherData.sky(code);
        WeatherGlyph g = WeatherGlyph.icon(getContext(), "meteocons-fill", sky, day, code, size, this, false);
        if (g == null) g = WeatherGlyph.build(sky, day, size, look.text, look.accent, look.muted);
        glyphs.add(g);
        return g;
    }

    // ---- drawing ------------------------------------------------------------------------------

    @Override
    protected void onDraw(Canvas c) {
        float u = look.unit, w = getWidth(), h = getHeight();
        if (data == null) {
            text(c, failed ? "Weather is unavailable right now" : "Loading weather…", look.body, look.muted,
                    30 * u, 0, h * 0.5f, Paint.Align.LEFT);
            return;
        }
        boolean top = sections.contains("now") || sections.contains("details");
        float topH = 300, hourH = 210, dayH = 240, gap = 30;
        float total = 0;
        for (String s : sections) {
            if (s.equals("hourly")) total += hourH + gap;
            else if (s.equals("daily")) total += dayH + gap;
        }
        if (top) total += topH + gap;
        total -= gap;
        float fit = Math.min(1.2f, h / Math.max(1f, total * u));
        float y = 0;
        boolean topDone = false;
        for (String s : sections) {
            if ((s.equals("now") || s.equals("details")) && !topDone) {
                topDone = true;
                drawTop(c, y, w, topH * u * fit);
                y += (topH + gap) * u * fit;
            } else if (s.equals("hourly")) {
                drawHourly(c, y, w, hourH * u * fit);
                y += (hourH + gap) * u * fit;
            } else if (s.equals("daily")) {
                drawDaily(c, y, w, dayH * u * fit);
                y += (dayH + gap) * u * fit;
            }
        }
        if(snapshot!=null)FeedFreshness.draw(c,getWidth(),getHeight(),ctx.scale(),ctx,look.body,look.muted,
                invalidFeed?(data==null?"unavailable":"stale"):snapshot.state(System.currentTimeMillis(),MAX_AGE_MS),checkedAt);
    }

    private void drawTop(Canvas c, float y, float w, float h) {
        float u = look.unit * (h / (300 * look.unit));
        boolean now = sections.contains("now"), details = sections.contains("details");
        float nowW = details && now ? w * 0.4f : now ? w : 0;
        if (now) {
            nowGlyph.draw(c, 70 * u, y + 105 * u);
            float tx = 150 * u;
            text(c, WeatherData.degrees(data.temp), look.number, look.text, 132 * u, tx, y + 150 * u, Paint.Align.LEFT);
            text(c, WeatherData.describe(data.code), look.label, look.text, 32 * u, 0, y + 210 * u, Paint.Align.LEFT);
            String hilo = data.days.isEmpty() ? "" : "   H " + WeatherData.degrees(data.days.get(0).high)
                    + "  L " + WeatherData.degrees(data.days.get(0).low);
            text(c, "Feels like " + WeatherData.degrees(data.feels) + hilo, look.label, look.muted, 25 * u, 0,
                    y + 252 * u, Paint.Align.LEFT);
            if (!placeName.isEmpty()) text(c, placeName, look.label, look.muted, 22 * u, 0, y + 290 * u, Paint.Align.LEFT);
        }
        if (!details) return;
        float x0 = nowW + (now ? 30 * u : 0), cw = (w - x0) / 4f, ch = h / 2f;
        boolean f = "fahrenheit".equals(units);
        DayRow today = data.days.isEmpty() ? null : data.days.get(0);
        Astro.MoonPhase moon = Astro.moon(System.currentTimeMillis());
        String[][] cells = {
                {"Rain chance", today == null ? "—" : Math.round(today.rain) + "%",
                        f ? String.format(Locale.US, "%.2f in now", data.precip) : String.format(Locale.US, "%.1f mm now", data.precip)},
                {"Wind", Math.round(data.wind) + (f ? " mph" : " km/h"), compass(data.windDir) + " · gusts " + Math.round(data.gusts)},
                {"Humidity", Math.round(data.humidity) + "%", ""},
                {"UV index", String.format(Locale.US, "%.0f", data.uv), today == null ? "" : uvWord(today.uvMax) + " · max " + Math.round(today.uvMax)},
                {"Pressure", f ? String.format(Locale.US, "%.2f", data.pressure * 0.0295300) : Math.round(data.pressure) + "",
                        f ? "inHg" : "hPa"},
                {"Sunrise", time(data.sunrise), ""},
                {"Sunset", time(data.sunset), data.daylightMin < 0 ? "" : (data.daylightMin / 60) + "h " + (data.daylightMin % 60) + "m of light"},
                {"Moon", moon.name, moon.percent() + "% lit"},
        };
        line.setColor(withAlpha(look.muted, 60));
        line.setStrokeWidth(Math.max(1f, 1.5f * u));
        for (int i = 0; i < cells.length; i++) {
            float cx = x0 + (i % 4) * cw, cy = y + (i / 4) * ch;
            c.drawLine(cx, cy + 8 * u, cx, cy + ch - 16 * u, line);
            float pad = 18 * u;
            text(c, cells[i][0], look.label, look.muted, 21 * u, cx + pad, cy + 40 * u, Paint.Align.LEFT);
            float size = fitSize(cells[i][1], look.number, 50 * u, cw - pad * 1.5f);
            text(c, cells[i][1], look.number, look.text, size, cx + pad, cy + 98 * u, Paint.Align.LEFT);
            if (!cells[i][2].isEmpty()) {
                float s2 = fitSize(cells[i][2], look.label, 20 * u, cw - pad * 1.5f);
                text(c, cells[i][2], look.label, i == 0 ? look.accent : look.muted, s2, cx + pad, cy + 130 * u, Paint.Align.LEFT);
            }
        }
    }

    private void drawHourly(Canvas c, float y, float w, float h) {
        float u = look.unit * (h / (210 * look.unit));
        text(c, "Next 24 hours", look.label, look.muted, 22 * u, 0, y + 24 * u, Paint.Align.LEFT);
        List<Hour> hs = data.hours;
        int n = hs.size();
        if (n < 2) return;
        double min = Double.MAX_VALUE, max = -Double.MAX_VALUE;
        for (Hour hr : hs) {
            min = Math.min(min, hr.temp);
            max = Math.max(max, hr.temp);
        }
        double span = Math.max(1, max - min);
        float left = 24 * u, right = w - 24 * u, top = y + 70 * u, bottom = y + 122 * u;
        float step = (right - left) / (n - 1);
        // Rain chance as soft bars behind the curve.
        paint.setStyle(Paint.Style.FILL);
        for (int i = 0; i < n; i++) {
            double p = hs.get(i).rain;
            if (Double.isNaN(p) || p < 5) continue;
            paint.setColor(withAlpha(look.accent, 46));
            float bh = (float) (p / 100.0) * 60 * u;
            c.drawRect(left + i * step - step * 0.32f, bottom + 6 * u - bh, left + i * step + step * 0.32f, bottom + 6 * u, paint);
        }
        curve.rewind();
        for (int i = 0; i < n; i++) {
            float px = left + i * step;
            float py = (float) (bottom - (hs.get(i).temp - min) / span * (bottom - top));
            if (i == 0) curve.moveTo(px, py);
            else {
                float prevX = left + (i - 1) * step;
                float prevY = (float) (bottom - (hs.get(i - 1).temp - min) / span * (bottom - top));
                curve.cubicTo((prevX + px) / 2f, prevY, (prevX + px) / 2f, py, px, py);
            }
        }
        line.setColor(look.accent);
        line.setStrokeWidth(3.5f * u);
        c.drawPath(curve, line);
        int g = 0;
        for (int i = 0; i < n; i += 3) {
            Hour hr = hs.get(i);
            float px = left + i * step;
            float py = (float) (bottom - (hr.temp - min) / span * (bottom - top));
            paint.setColor(look.text);
            c.drawCircle(px, py, 5 * u, paint);
            text(c, WeatherData.degrees(hr.temp), look.number, look.text, 26 * u, px, py - 14 * u, Paint.Align.CENTER);
            if (g < hourGlyphs.size()) hourGlyphs.get(g++).draw(c, px, y + 154 * u);
            text(c, i == 0 ? "Now" : hour(hr.time), look.label, look.muted, 20 * u, px, y + 200 * u, Paint.Align.CENTER);
        }
    }

    private void drawDaily(Canvas c, float y, float w, float h) {
        float u = look.unit * (h / (240 * look.unit));
        text(c, "7-day forecast", look.label, look.muted, 22 * u, 0, y + 24 * u, Paint.Align.LEFT);
        int n = data.days.size();
        if (n == 0) return;
        double min = Double.MAX_VALUE, max = -Double.MAX_VALUE;
        for (DayRow r : data.days) {
            min = Math.min(min, r.low);
            max = Math.max(max, r.high);
        }
        double span = Math.max(1, max - min);
        float cw = w / n;
        LocalDate today = LocalDate.now();
        line.setStrokeWidth(Math.max(1f, 1.5f * u));
        for (int i = 0; i < n; i++) {
            DayRow r = data.days.get(i);
            float cx = cw * i + cw / 2f;
            if (i > 0) {
                line.setColor(withAlpha(look.muted, 50));
                c.drawLine(cw * i, y + 48 * u, cw * i, y + h - 6 * u, line);
            }
            String name = r.date.equals(today) ? "Today" : r.date.getDayOfWeek().getDisplayName(TextStyle.SHORT, Locale.getDefault());
            text(c, name, look.label, i == 0 ? look.accent : look.text, 24 * u, cx, y + 66 * u, Paint.Align.CENTER);
            if (i < dayGlyphs.size()) dayGlyphs.get(i).draw(c, cx, y + 112 * u);
            text(c, WeatherData.degrees(r.high), look.number, look.text, 34 * u, cx, y + 180 * u, Paint.Align.CENTER);
            text(c, WeatherData.degrees(r.low), look.number, look.muted, 26 * u, cx, y + 212 * u, Paint.Align.CENTER);
            // This day's range on the week's scale.
            float bx0 = cx - cw * 0.32f, bx1 = cx + cw * 0.32f, by = y + 226 * u;
            line.setColor(withAlpha(look.muted, 50));
            line.setStrokeWidth(4 * u);
            c.drawLine(bx0, by, bx1, by, line);
            line.setColor(look.accent);
            c.drawLine(bx0 + (float) ((r.low - min) / span) * (bx1 - bx0), by,
                    bx0 + (float) ((r.high - min) / span) * (bx1 - bx0), by, line);
            line.setStrokeWidth(Math.max(1f, 1.5f * u));
            if (!Double.isNaN(r.rain) && r.rain >= 20) {
                text(c, Math.round(r.rain) + "%", look.label, look.accent, 18 * u, cx + cw * 0.36f, y + 112 * u + 30 * u, Paint.Align.RIGHT);
            }
        }
    }

    // ---- helpers ------------------------------------------------------------------------------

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

    private String time(String iso) {
        if (iso == null) return "—";
        LocalDateTime t = LocalDateTime.parse(iso);
        if (clock24) return String.format(Locale.ROOT, "%02d:%02d", t.getHour(), t.getMinute());
        int h = t.getHour() % 12 == 0 ? 12 : t.getHour() % 12;
        return String.format(Locale.US, "%d:%02d %s", h, t.getMinute(), t.getHour() < 12 ? "AM" : "PM");
    }

    private String hour(LocalDateTime t) {
        if (clock24) return String.format(Locale.ROOT, "%02d", t.getHour());
        int h = t.getHour() % 12 == 0 ? 12 : t.getHour() % 12;
        return h + (t.getHour() < 12 ? "a" : "p");
    }

    private static String compass(double deg) {
        if (Double.isNaN(deg)) return "";
        String[] names = {"N", "NE", "E", "SE", "S", "SW", "W", "NW"};
        return names[(int) Math.round(((deg % 360) + 360) % 360 / 45.0) % 8];
    }

    private static String uvWord(double uv) {
        if (Double.isNaN(uv)) return "";
        return uv < 3 ? "Low" : uv < 6 ? "Moderate" : uv < 8 ? "High" : uv < 11 ? "Very high" : "Extreme";
    }

    private static int withAlpha(int color, int alpha) {
        return (color & 0x00FFFFFF) | (Math.max(0, Math.min(255, alpha)) << 24);
    }

    private static double num(JsonObject o, String key) {
        JsonElement e = o.get(key);
        return e == null || e.isJsonNull() ? Double.NaN : e.getAsDouble();
    }

    private static double at(JsonObject o, String key, int i) {
        JsonArray a = o.getAsJsonArray(key);
        if (a == null || i >= a.size() || a.get(i).isJsonNull()) return Double.NaN;
        return a.get(i).getAsDouble();
    }
}
