package com.gathin.tvhome.design;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

import java.time.ZonedDateTime;
import java.time.ZoneId;

public class SkyTest {
    private static final double NYC_LAT = 40.7128, NYC_LON = -74.006;
    private static final ZoneId NEW_YORK = ZoneId.of("America/New_York");

    private static long at(int year, int month, int day, int hour, int minute) {
        return ZonedDateTime.of(year, month, day, hour, minute, 0, 0, NEW_YORK).toInstant().toEpochMilli();
    }

    @Test
    public void summerNoonInNewYorkIsHighAndMidnightIsBelowTheHorizon() {
        // Solar noon is about 12:57 EDT at the solstice; the sun peaks near 72.7°.
        double noon = Sky.elevation(NYC_LAT, NYC_LON, at(2026, 6, 21, 12, 57));
        assertTrue("noon " + noon, noon > 60 && noon < 75);
        assertEquals(72.7, noon, 0.6);
        double midnight = Sky.elevation(NYC_LAT, NYC_LON, at(2026, 6, 21, 0, 57));
        assertTrue("midnight " + midnight, midnight < 0);
    }

    @Test
    public void winterNoonIsLowAndSunriseIsNearTheHorizon() {
        double noon = Sky.elevation(NYC_LAT, NYC_LON, at(2026, 12, 21, 11, 54));
        assertEquals(25.9, noon, 0.8);
        // Sunrise in New York on the winter solstice is about 07:17 EST (geometric ≈ -0.8°).
        double sunrise = Sky.elevation(NYC_LAT, NYC_LON, at(2026, 12, 21, 7, 17));
        assertEquals(-0.8, sunrise, 1.0);
    }

    @Test
    public void paletteHoldsAtTheEndsAndBlendsBetweenKeys() {
        assertArrayEquals(Sky.palette(-40), Sky.palette(-18));
        assertArrayEquals(Sky.palette(90), Sky.palette(55));
        assertArrayEquals(Sky.palette(Double.NaN), Sky.palette(-90));
        int[] low = Sky.palette(-3), high = Sky.palette(1), mid = Sky.palette(-1);
        for (int c = 0; c < 3; c++) {
            for (int shift = 0; shift <= 16; shift += 8) {
                int a = (low[c] >> shift) & 0xFF, b = (high[c] >> shift) & 0xFF, m = (mid[c] >> shift) & 0xFF;
                assertTrue(m >= Math.min(a, b) && m <= Math.max(a, b));
            }
            assertEquals(0xFF, mid[c] >>> 24);
        }
    }

    @Test
    public void daySkyIsBrighterThanNightAtTheHorizon() {
        int day = Sky.palette(40)[2], night = Sky.palette(-20)[2];
        assertTrue(luminance(day) > luminance(night) + 100);
        // Moving through dusk never jumps: neighbouring elevations stay close.
        for (double e = -20; e < 60; e += 0.5) {
            int[] a = Sky.palette(e), b = Sky.palette(e + 0.5);
            for (int c = 0; c < 3; c++) assertTrue(Math.abs(luminance(a[c]) - luminance(b[c])) < 24);
        }
    }

    private static double luminance(int argb) {
        return 0.2126 * ((argb >> 16) & 0xFF) + 0.7152 * ((argb >> 8) & 0xFF) + 0.0722 * (argb & 0xFF);
    }
}
