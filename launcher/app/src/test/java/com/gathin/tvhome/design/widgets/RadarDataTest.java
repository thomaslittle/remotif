package com.gathin.tvhome.design.widgets;
import org.junit.Test;
import static org.junit.Assert.*;
import java.lang.reflect.Method;

public class RadarDataTest {
    @Test public void nearestStationMustBeNexradAndNearby() throws Exception {
        Class<?> type;
        try { type=Class.forName("com.gathin.tvhome.design.widgets.RadarData"); }
        catch(ClassNotFoundException e) { fail("Radar source selection is missing"); return; }
        Method m=type.getDeclaredMethod("nearest", String.class, double.class, double.class);
        m.setAccessible(true);
        String json="{\"radars\":[{\"id\":\"USCOMP\",\"type\":\"COMPOSITE\",\"lat\":40,\"lon\":-90},{\"id\":\"ILX\",\"type\":\"NEXRAD\",\"lat\":40.15,\"lon\":-89.337}]}";
        assertEquals("ILX",m.invoke(null,json,40.0,-90.0));
        assertNull(m.invoke(null,json,0.0,0.0));
    }
    @Test public void realScanTimestampsAreFilteredAndSorted() {
        String json="{\"scans\":[{\"ts\":\"2026-10-29T04:58Z\"},{\"ts\":\"2026-10-29T03:03Z\"},{\"ts\":\"2026-10-29T06:00Z\"}]}";
        long now=java.time.Instant.parse("2026-10-29T05:00:00Z").toEpochMilli();
        java.util.List<Long> scans=RadarData.scans(json,now);
        assertEquals(2,scans.size());assertTrue(scans.get(0)<scans.get(1));
        assertTrue(RadarData.hasProduct("{\"products\":[{\"id\":\"N0S\"}]}","N0S"));
        assertFalse(RadarData.hasProduct("{\"products\":[{\"id\":\"N0B\"}]}","N0S"));
    }
}
