package com.gathin.tvhome.design.widgets;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.time.LocalDate;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;

/** Open-Meteo request and response model for weather and forecast. Pure Java, unit tested. */
public final class WeatherData {

    /** Glyph families drawn by {@link WeatherGlyph}. */
    public enum Sky { CLEAR, PARTLY, CLOUDY, FOG, DRIZZLE, RAIN, SNOW, STORM }

    public final double temperature;
    public final int code;
    public final boolean day;
    /** Today's high and low, NaN when absent. */
    public final double high, low;
    /** Current wind and gusts in km/h; NaN when the response has none. */
    public final double wind, gusts;
    public final List<Day> days;

    public static final class Day {
        public final LocalDate date;
        public final int code;
        public final double high, low;

        Day(LocalDate date, int code, double high, double low) {
            this.date = date;
            this.code = code;
            this.high = high;
            this.low = low;
        }
    }

    private WeatherData(double temperature, int code, boolean day, double high, double low,
                        double wind, double gusts, List<Day> days) {
        this.temperature = temperature;
        this.wind = wind;
        this.gusts = gusts;
        this.code = code;
        this.day = day;
        this.high = high;
        this.low = low;
        this.days = days;
    }

    /** One request serves both weather (current + today) and forecast (up to 7 days). */
    public static String url(double latitude, double longitude, String units) {
        String unit = "fahrenheit".equals(units) ? "fahrenheit" : "celsius";
        return String.format(Locale.ROOT,
                "https://api.open-meteo.com/v1/forecast?latitude=%.4f&longitude=%.4f"
                        + "&current=temperature_2m,weather_code,is_day,wind_speed_10m,wind_gusts_10m"
                        + "&daily=weather_code,temperature_2m_max,temperature_2m_min"
                        + "&temperature_unit=%s&wind_speed_unit=kmh&timezone=auto&forecast_days=7",
                latitude, longitude, unit);
    }

    public static String cacheKey(double latitude, double longitude, String units) {
        return String.format(Locale.ROOT, "openmeteo-%.3f-%.3f-%s", latitude, longitude,
                "fahrenheit".equals(units) ? "f" : "c");
    }

    /** Null when the body is not a usable Open-Meteo response. */
    public static WeatherData parse(String body) {
        if (body == null || body.isEmpty()) return null;
        try {
            JsonObject root = JsonParser.parseString(body).getAsJsonObject();
            JsonObject current = obj(root, "current");
            double temp = current == null ? Double.NaN : num(current.get("temperature_2m"));
            int code = current == null ? -1 : (int) num(current.get("weather_code"), -1);
            boolean day = current == null || num(current.get("is_day"), 1) != 0;
            double wind = current == null ? Double.NaN : num(current.get("wind_speed_10m"));
            double gusts = current == null ? Double.NaN : num(current.get("wind_gusts_10m"));
            List<Day> days = new ArrayList<>();
            JsonObject daily = obj(root, "daily");
            if (daily != null) {
                JsonArray time = arr(daily, "time");
                JsonArray codes = arr(daily, "weather_code");
                JsonArray max = arr(daily, "temperature_2m_max");
                JsonArray min = arr(daily, "temperature_2m_min");
                int n = time == null ? 0 : time.size();
                for (int i = 0; i < n; i++) {
                    try {
                        LocalDate date = LocalDate.parse(time.get(i).getAsString());
                        double hi = at(max, i), lo = at(min, i);
                        if (Double.isNaN(hi) || Double.isNaN(lo)) continue;
                        days.add(new Day(date, (int) (codes == null ? -1 : num(codes.get(i), -1)), hi, lo));
                    } catch (RuntimeException skip) {
                        // A malformed day is dropped; the rest of the forecast still renders.
                    }
                }
            }
            if (Double.isNaN(temp) && days.isEmpty()) return null;
            double hi = days.isEmpty() ? Double.NaN : days.get(0).high;
            double lo = days.isEmpty() ? Double.NaN : days.get(0).low;
            return new WeatherData(temp, code, day, hi, lo, wind, gusts, Collections.unmodifiableList(days));
        } catch (RuntimeException e) {
            return null;
        }
    }

    /**
     * Current conditions as the TV's look preview shows them ({@code remotif_shader_weather} /
     * {@code remotif_shader_daylight}); the data itself when nothing is previewed. Forecast days stay
     * real: a preview changes how now looks, not what tomorrow brings.
     */
    public static WeatherData previewed(WeatherData live, android.content.ContentResolver resolver) {
        String weather = com.gathin.tvhome.design.shader.Atmosphere.preview(resolver,
                com.gathin.tvhome.design.shader.Atmosphere.WEATHER_SETTING);
        String light = com.gathin.tvhome.design.shader.Atmosphere.preview(resolver,
                com.gathin.tvhome.design.shader.Atmosphere.DAYLIGHT_SETTING);
        if (live == null || (weather == null && light == null)) return live;
        int code = weather == null ? live.code : switch (weather) {
            case "clear", "windy" -> 0;
            case "partly" -> 2;
            case "cloudy" -> 3;
            case "fog" -> 45;
            case "drizzle" -> 53;
            case "rain" -> 63;
            case "snow" -> 73;
            case "storm", "hurricane" -> 95;
            case "hail" -> 96;
            default -> live.code;
        };
        boolean day = light == null ? live.day : light.equals("day");
        return new WeatherData(live.temperature, code, day, live.high, live.low, live.wind, live.gusts, live.days);
    }

    public boolean hasCurrent() {
        return !Double.isNaN(temperature);
    }

    /** Days starting at {@code today} (Open-Meteo's first day is the place's today). */
    public List<Day> from(LocalDate today, int count) {
        List<Day> out = new ArrayList<>();
        for (Day d : days) {
            if (d.date.isBefore(today)) continue;
            out.add(d);
            if (out.size() == count) break;
        }
        return out;
    }

    /** Rounded degrees with the degree sign; a typographic minus for negatives. */
    public static String degrees(double value) {
        long v = Math.round(value);
        if (v == 0) return "0°";
        return (v < 0 ? "−" + (-v) : Long.toString(v)) + "°";
    }

    /** WMO weather codes as Open-Meteo returns them. */
    public static String describe(int code) {
        switch (code) {
            case 0: return "Clear";
            case 1: return "Mostly clear";
            case 2: return "Partly cloudy";
            case 3: return "Overcast";
            case 45: return "Fog";
            case 48: return "Freezing fog";
            case 51: return "Light drizzle";
            case 53: return "Drizzle";
            case 55: return "Heavy drizzle";
            case 56: case 57: return "Freezing drizzle";
            case 61: return "Light rain";
            case 63: return "Rain";
            case 65: return "Heavy rain";
            case 66: case 67: return "Freezing rain";
            case 71: return "Light snow";
            case 73: return "Snow";
            case 75: return "Heavy snow";
            case 77: return "Snow grains";
            case 80: return "Light showers";
            case 81: return "Showers";
            case 82: return "Heavy showers";
            case 85: return "Snow showers";
            case 86: return "Heavy snow showers";
            case 95: return "Thunderstorm";
            case 96: case 99: return "Thunderstorm, hail";
            default: return "";
        }
    }

    /** Short condition for tight rows ("Partly cloudy" stays, "Thunderstorm, hail" → "Storms"). */
    public static String describeShort(int code) {
        switch (sky(code)) {
            case CLEAR: return code == 1 ? "Mostly clear" : "Clear";
            case PARTLY: return "Partly cloudy";
            case CLOUDY: return "Cloudy";
            case FOG: return "Fog";
            case DRIZZLE: return "Drizzle";
            case RAIN: return code >= 80 ? "Showers" : "Rain";
            case SNOW: return "Snow";
            default: return "Storms";
        }
    }

    public static Sky sky(int code) {
        if (code <= 1) return Sky.CLEAR;
        if (code == 2) return Sky.PARTLY;
        if (code == 3) return Sky.CLOUDY;
        if (code == 45 || code == 48) return Sky.FOG;
        if (code >= 51 && code <= 57) return Sky.DRIZZLE;
        if ((code >= 61 && code <= 67) || (code >= 80 && code <= 82)) return Sky.RAIN;
        if ((code >= 71 && code <= 77) || code == 85 || code == 86) return Sky.SNOW;
        if (code >= 95) return Sky.STORM;
        return Sky.CLOUDY;
    }

    private static JsonObject obj(JsonObject o, String key) {
        JsonElement v = o.get(key);
        return v != null && v.isJsonObject() ? v.getAsJsonObject() : null;
    }

    private static JsonArray arr(JsonObject o, String key) {
        JsonElement v = o.get(key);
        return v != null && v.isJsonArray() ? v.getAsJsonArray() : null;
    }

    private static double at(JsonArray a, int i) {
        return a == null || i >= a.size() ? Double.NaN : num(a.get(i));
    }

    private static double num(JsonElement v) {
        return num(v, Double.NaN);
    }

    private static double num(JsonElement v, double fallback) {
        if (v == null || !v.isJsonPrimitive() || !v.getAsJsonPrimitive().isNumber()) return fallback;
        return v.getAsDouble();
    }
}
