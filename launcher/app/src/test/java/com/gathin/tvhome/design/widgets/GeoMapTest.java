package com.gathin.tvhome.design.widgets;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import java.util.List;

import org.junit.Test;

public class GeoMapTest {

    @Test
    public void projectsEquirectangular() {
        GeoMap m = new GeoMap(10, 20, 360, 180, 90, -90);
        assertEquals(10, m.x(-180), 1e-4);
        assertEquals(190, m.x(0), 1e-4);
        assertEquals(370, m.x(180), 1e-4);
        assertEquals(20, m.y(90), 1e-4);
        assertEquals(110, m.y(0), 1e-4);
        assertEquals(200, m.y(-90), 1e-4);
    }

    @Test
    public void fitKeepsDegreesSquareAndCoversTheOrbit() {
        GeoMap m = GeoMap.fit(0, 0, 516, 180);
        double pxPerLon = m.width / 360.0;
        double pxPerLat = m.height / (m.latTop - m.latBottom);
        assertEquals(pxPerLon, pxPerLat, 1e-3);
        // The ISS reaches ±51.6°.
        assertTrue(m.latTop > 52 && m.latBottom < -52);
        assertTrue(m.height <= 180.01 && m.width <= 516.01);
        GeoMap tall = GeoMap.fit(0, 0, 400, 400);
        assertEquals(90, tall.latTop, 1e-9);
        assertEquals(-90, tall.latBottom, 1e-9);
    }

    @Test
    public void coastlineDecodes() {
        List<float[]> rings = GeoMap.coastline();
        assertTrue(rings.size() > 20);
        int points = 0;
        for (float[] r : rings) {
            points += r.length / 2;
            for (int i = 0; i < r.length; i += 2) {
                assertTrue(Math.abs(r[i]) <= 180 && Math.abs(r[i + 1]) <= 90);
            }
        }
        assertTrue(points > 500 && points < 2000);
    }

    @Test
    public void groundTrackInterpolatesSmoothly() {
        // Two real fixes ten minutes apart (wheretheiss.at positions).
        List<double[]> mid = GeoMap.between(1792515646, -51.75, 21.61, 1792516246, -39.00, 72.43, 60);
        assertEquals(9, mid.size());
        double prevLon = 21.61;
        for (double[] p : mid) {
            assertTrue(p[0] > -53 && p[0] < -38);
            assertTrue(p[1] > prevLon);
            prevLon = p[1];
        }
        assertTrue(GeoMap.between(0, 0, 0, 3 * 3600, 0, 0, 60).isEmpty());
    }

    @Test
    public void terminatorAtEquinoxIsNearlyMeridional() {
        // Sun over (0.5° N, 0°): the terminator runs along ±90° longitude.
        assertTrue(GeoMap.terminatorLatitude(0, 0.5, 0) < -80);
        assertEquals(0, GeoMap.terminatorLatitude(90, 0.5, 0), 1e-6);
        assertEquals(-180, GeoMap.wrap(180), 1e-9);
        assertEquals(-170, GeoMap.wrap(190), 1e-9);
    }
}
