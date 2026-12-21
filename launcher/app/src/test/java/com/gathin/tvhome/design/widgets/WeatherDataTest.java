package com.gathin.tvhome.design.widgets;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.time.LocalDate;
import java.util.List;

import org.junit.Test;

public class WeatherDataTest {

    @Test
    public void parsesCurrentAndDaily() {
        WeatherData w = WeatherData.parse(Fixtures.read("openmeteo_nyc.json"));
        assertEquals(69.3, w.temperature, 1e-9);
        assertEquals(0, w.code);
        assertTrue(w.day);
        assertEquals(69.4, w.high, 1e-9);
        assertEquals(46.4, w.low, 1e-9);
        assertEquals(7, w.days.size());
        List<WeatherData.Day> four = w.from(LocalDate.of(2026, 10, 21), 4);
        assertEquals(4, four.size());
        assertEquals(LocalDate.of(2026, 10, 21), four.get(0).date);
        assertEquals(3, four.get(0).code);
    }

    @Test
    public void rejectsGarbage() {
        assertNull(WeatherData.parse(null));
        assertNull(WeatherData.parse("<html>"));
        assertNull(WeatherData.parse("{\"error\":true,\"reason\":\"x\"}"));
    }

    @Test
    public void urlAndFormatting() {
        String url = WeatherData.url(40.7128, -74.006, "fahrenheit");
        assertTrue(url.contains("latitude=40.7128&longitude=-74.0060"));
        assertTrue(url.contains("temperature_unit=fahrenheit"));
        assertTrue(url.contains("is_day"));
        assertTrue(url.contains("wind_speed_10m,wind_gusts_10m"));
        assertTrue(url.contains("wind_speed_unit=kmh"));
        assertTrue(WeatherData.url(1, 2, "kelvin").contains("temperature_unit=celsius"));
        assertEquals("69°", WeatherData.degrees(69.3));
        assertEquals("−3°", WeatherData.degrees(-3.4));
        assertEquals("0°", WeatherData.degrees(-0.2));
    }

    @Test
    public void codesMapToSkies() {
        assertEquals(WeatherData.Sky.CLEAR, WeatherData.sky(0));
        assertEquals(WeatherData.Sky.PARTLY, WeatherData.sky(2));
        assertEquals(WeatherData.Sky.FOG, WeatherData.sky(48));
        assertEquals(WeatherData.Sky.DRIZZLE, WeatherData.sky(53));
        assertEquals(WeatherData.Sky.RAIN, WeatherData.sky(81));
        assertEquals(WeatherData.Sky.SNOW, WeatherData.sky(86));
        assertEquals(WeatherData.Sky.STORM, WeatherData.sky(99));
        assertEquals("Overcast", WeatherData.describe(3));
        assertEquals("Showers", WeatherData.describeShort(81));
    }
}
