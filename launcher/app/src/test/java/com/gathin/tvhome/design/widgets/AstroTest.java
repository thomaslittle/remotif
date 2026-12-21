package com.gathin.tvhome.design.widgets;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import java.time.Instant;
import java.time.LocalDate;

import org.junit.Test;

public class AstroTest {

    private static long t(String iso) {
        return Instant.parse(iso).toEpochMilli();
    }

    @Test
    public void newMoonIsDarkAndNamed() {
        Astro.MoonPhase m = Astro.moon(t("2024-01-11T11:57:00Z"));
        assertTrue(m.illumination < 0.01);
        assertEquals("New Moon", m.name);
    }

    @Test
    public void fullMoonIsLit() {
        Astro.MoonPhase m = Astro.moon(t("2024-01-25T17:54:00Z"));
        assertTrue(m.illumination > 0.99);
        assertEquals("Full Moon", m.name);
        assertEquals(100, m.percent());
    }

    @Test
    public void quartersAreHalfLitAndOrdered() {
        Astro.MoonPhase first = Astro.moon(t("2024-01-18T03:53:00Z"));
        assertEquals(0.5, first.illumination, 0.03);
        assertTrue(first.waxing);
        assertEquals("First Quarter", first.name);
        Astro.MoonPhase last = Astro.moon(t("2024-02-02T23:18:00Z"));
        assertEquals(0.5, last.illumination, 0.03);
        assertFalse(last.waxing);
        assertEquals("Last Quarter", last.name);
    }

    @Test
    public void crescentsAndGibbous() {
        assertEquals("Waxing Crescent", Astro.moon(t("2024-01-14T12:00:00Z")).name);
        Astro.MoonPhase g = Astro.moon(t("2024-01-21T12:00:00Z"));
        assertEquals("Waxing Gibbous", g.name);
        assertTrue(g.illumination > 0.7 && g.illumination < 0.9);
        assertEquals("Waning Gibbous", Astro.moon(t("2024-01-29T12:00:00Z")).name);
        assertEquals("Waning Crescent", Astro.moon(t("2024-02-06T12:00:00Z")).name);
        // Full moon 2025-10-07 03:47 UTC.
        assertTrue(Astro.moon(t("2025-10-07T03:47:00Z")).illumination > 0.99);
    }

    @Test
    public void newYorkEquinoxIsAboutTwelveHours() {
        Astro.SunDay d = Astro.sun(LocalDate.of(2024, 3, 20), 40.7128, -74.006, -240);
        assertEquals(Astro.SunDay.NORMAL, d.kind);
        long hours12 = 12 * 3_600_000L;
        assertTrue(d.daylightMillis() > hours12 && d.daylightMillis() < hours12 + 20 * 60_000L);
        // timeanddate.com: sunrise 06:59 EDT, sunset 19:11 EDT.
        assertNear(t("2024-03-20T10:59:00Z"), d.sunrise, 3);
        assertNear(t("2024-03-20T23:11:00Z"), d.sunset, 3);
        assertNear(t("2024-03-20T17:03:30Z"), d.noon, 2);
    }

    @Test
    public void londonMidsummer() {
        Astro.SunDay d = Astro.sun(LocalDate.of(2024, 6, 21), 51.5074, -0.1278, 60);
        assertNear(t("2024-06-21T03:43:00Z"), d.sunrise, 3);
        assertNear(t("2024-06-21T20:21:00Z"), d.sunset, 3);
    }

    @Test
    public void sydneyUsesTheLocalDate() {
        Astro.SunDay d = Astro.sun(LocalDate.of(2024, 12, 21), -33.8688, 151.2093, 660);
        assertNear(t("2024-12-20T18:41:00Z"), d.sunrise, 3);
        assertNear(t("2024-12-21T09:05:00Z"), d.sunset, 3);
    }

    @Test
    public void polarDayAndNight() {
        assertEquals(Astro.SunDay.POLAR_DAY, Astro.sun(LocalDate.of(2024, 6, 21), 69.65, 18.96, 120).kind);
        assertEquals(Astro.SunDay.POLAR_NIGHT, Astro.sun(LocalDate.of(2024, 12, 21), 69.65, 18.96, 60).kind);
    }

    @Test
    public void elevationAndSubsolarPoint() {
        double noon = Astro.sunElevation(t("2024-03-20T17:03:30Z"), 40.7128, -74.006);
        assertEquals(90 - 40.7, noon, 1.0);
        assertTrue(Astro.sunElevation(t("2024-03-20T05:00:00Z"), 40.7128, -74.006) < -30);
        double[] ss = Astro.subsolar(t("2024-03-20T12:00:00Z"));
        assertEquals(0.35, ss[0], 0.4);
        assertEquals(1.9, ss[1], 1.0);
    }

    private static void assertNear(long expected, long actual, int minutes) {
        assertTrue("expected " + Instant.ofEpochMilli(expected) + " got " + Instant.ofEpochMilli(actual),
                Math.abs(expected - actual) <= minutes * 60_000L);
    }
}
