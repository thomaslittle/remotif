package com.gathin.tvhome.design.shader;

import android.content.ContentResolver;
import android.provider.Settings;

import com.gathin.tvhome.design.Sky;
import com.gathin.tvhome.design.widgets.WeatherData;

import java.time.LocalDate;
import java.util.Locale;

/**
 * Live conditions for the {@code atmos} shader: cloud cover, rain, snow and fog from the current
 * Open-Meteo WMO code, daylight from the real sun elevation, and the season from the date (flipped
 * south of the equator). The renderer eases toward each new value, so changes cross-fade.
 *
 * <p>Two {@code Settings.Global} preview overrides let a person audition a look; designs never set
 * them: {@code remotif_shader_weather} = clear | partly | cloudy | fog | drizzle | rain | snow |
 * storm | hail | windy | hurricane, and {@code remotif_shader_daylight} = day | dusk | night. Clearing them returns to live.
 */
public final class Atmosphere {
    public static final String WEATHER_SETTING = "remotif_shader_weather";
    public static final String DAYLIGHT_SETTING = "remotif_shader_daylight";

    public final float cloud, rain, snow, fog;
    /** -1 night .. 0 horizon .. 1 high sun. */
    public final float daylight;
    /** 0..1 from January 1 (northern-hemisphere phase). */
    public final float season;
    public final boolean storm;
    /** Sustained wind and gusts, 0-1 (100 km/h = 1); drive rain slant, gusts and leaf speed. */
    public final float wind, gust;
    public final boolean hail;
    /** Moon cycle 0-1 (0 new, 0.5 full) and illuminated fraction, from the real ephemeris. */
    public final float moonCycle, moonLit;

    Atmosphere(float cloud, float rain, float snow, float fog, float daylight, float season, boolean storm,
               float wind, float gust, boolean hail, float moonCycle, float moonLit) {
        this.wind = wind;
        this.gust = gust;
        this.hail = hail;
        this.moonCycle = moonCycle;
        this.moonLit = moonLit;
        this.cloud = cloud;
        this.rain = rain;
        this.snow = snow;
        this.fog = fog;
        this.daylight = daylight;
        this.season = season;
        this.storm = storm;
    }

    /** {@code code} is the WMO weather code, or negative when unknown (a calm, lightly clouded sky). */
    public static Atmosphere of(int code, double windKmh, double gustKmh, double latitude,
                                double longitude, long epochMs, ContentResolver resolver) {
        String forced = setting(resolver, WEATHER_SETTING);
        float wind = Double.isNaN(windKmh) ? 0.12f : (float) Math.min(1, Math.max(0, windKmh / 100.0));
        float gust = Double.isNaN(gustKmh) ? wind : (float) Math.min(1, Math.max(0, gustKmh / 100.0));
        boolean hail = code == 96 || code == 99;
        if (forced != null) {
            switch (forced) {
                case "hail" -> { hail = true; code = 99; forced = "storm"; }
                case "windy" -> { wind = 0.6f; gust = 0.85f; forced = "partly"; }
                case "hurricane" -> { wind = 1f; gust = 1f; code = 65; forced = "rain"; }
                default -> {
                }
            }
        }
        WeatherData.Sky sky = forced != null ? forcedSky(forced) : null;
        if (sky == null) sky = code < 0 ? WeatherData.Sky.PARTLY : WeatherData.sky(code);
        float cloud, rain = 0, snow = 0, fog = 0;
        switch (sky) {
            case CLEAR -> cloud = code == 1 ? 0.18f : 0.06f;
            case PARTLY -> cloud = 0.42f;
            case CLOUDY -> cloud = 0.82f;
            case FOG -> { cloud = 0.6f; fog = 1f; }
            case DRIZZLE -> { cloud = 0.75f; rain = 0.35f; fog = 0.2f; }
            case RAIN -> { cloud = 0.85f; rain = code == 65 || code == 82 ? 1f : 0.75f; fog = 0.15f; }
            case SNOW -> { cloud = 0.75f; snow = code == 75 || code == 86 ? 1f : 0.7f; fog = 0.15f; }
            case STORM -> { cloud = 1f; rain = 1f; fog = 0.1f; }
            default -> cloud = 0.4f;
        }

        double elevation = Sky.elevation(latitude, longitude, epochMs);
        float daylight = (float) Math.max(-1, Math.min(1, elevation / 45.0));
        String light = setting(resolver, DAYLIGHT_SETTING);
        if (light != null) {
            switch (light) {
                case "day" -> daylight = 0.75f;
                case "dusk" -> daylight = 0.03f;
                case "night" -> daylight = -0.8f;
                default -> {
                }
            }
        }
        LocalDate date = java.time.Instant.ofEpochMilli(epochMs).atZone(java.time.ZoneId.systemDefault()).toLocalDate();
        float season = (date.getDayOfYear() - 1) / (float) date.lengthOfYear();
        if (latitude < 0) season = (season + 0.5f) % 1f;
        com.gathin.tvhome.design.widgets.Astro.MoonPhase moon =
                com.gathin.tvhome.design.widgets.Astro.moon(epochMs);
        float moonCycle = (float) (moon.ageDays / 29.530588853);
        if (wind >= 0.9f && rain > 0) { cloud = 1f; rain = 1f; }
        return new Atmosphere(cloud, rain, snow, fog, daylight, season, sky == WeatherData.Sky.STORM,
                wind, Math.max(wind, gust), hail, moonCycle - (float) Math.floor(moonCycle),
                (float) moon.illumination);
    }

    private static WeatherData.Sky forcedSky(String value) {
        return switch (value) {
            case "clear" -> WeatherData.Sky.CLEAR;
            case "partly" -> WeatherData.Sky.PARTLY;
            case "cloudy" -> WeatherData.Sky.CLOUDY;
            case "fog" -> WeatherData.Sky.FOG;
            case "drizzle" -> WeatherData.Sky.DRIZZLE;
            case "rain" -> WeatherData.Sky.RAIN;
            case "snow" -> WeatherData.Sky.SNOW;
            case "storm" -> WeatherData.Sky.STORM;
            default -> null;
        };
    }

    /**
     * The preview override for {@code key} ({@link #WEATHER_SETTING} or {@link #DAYLIGHT_SETTING}),
     * lower-cased, or null when the TV shows live conditions. Widgets use it so a previewed night or
     * rain reads the same across the whole Home, not only in the sky.
     */
    public static String preview(ContentResolver resolver, String key) {
        return setting(resolver, key);
    }

    private static String setting(ContentResolver resolver, String key) {
        try {
            String v = Settings.Global.getString(resolver, key);
            return v == null || v.trim().isEmpty() ? null : v.trim().toLowerCase(Locale.ROOT);
        } catch (RuntimeException e) {
            return null;
        }
    }
}
