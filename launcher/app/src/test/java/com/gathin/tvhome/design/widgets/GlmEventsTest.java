package com.gathin.tvhome.design.widgets;

import org.junit.Test;
import java.time.Instant;
import static org.junit.Assert.*;

public class GlmEventsTest {
    @Test public void picksCoverageAndLatestCompleteFrame() {
        assertEquals("goes19", GlmEvents.satellite(40.7, -74.0));
        assertEquals("goes18", GlmEvents.satellite(37.8, -122.4));
        assertNull(GlmEvents.satellite(48.8, 2.3));
        String xml="<Key>GLM-L2-LCFA/2026/302/06/OR_GLM-L2-LCFA_G19_s20263020600000_e20263020600200_c20263020600220.nc</Key>"
                +"<Key>GLM-L2-LCFA/2026/302/06/OR_GLM-L2-LCFA_G19_s20263020600200_e20263020600400_c20263020600420.nc</Key>"
                +"<Key>GLM-L2-LCFA/2026/302/06/OR_GLM-L2-LCFA_G19_s20263020601000_e20263020601200_c20263020601221.nc</Key>";
        long now=Instant.parse("2026-10-29T06:01:25Z").toEpochMilli();
        String key=GlmEvents.latestKey(xml,now);
        assertNotNull(key);
        assertTrue(key.contains("s20263020601000"));
    }
    @Test public void ignoresUnfinishedAndMalformedFrames() {
        String xml="<Key>GLM-L2-LCFA/2026/302/05/OR_GLM-L2-LCFA_G19_s20263020559400_e20263020600000_c20263020600022.nc</Key>"
                +"<Key>GLM-L2-LCFA/2026/302/06/OR_GLM-L2-LCFA_G19_s20263020600000_e20263020600200_c20263020600220.nc</Key>";
        long now=Instant.parse("2026-10-29T06:00:10Z").toEpochMilli();
        String key=GlmEvents.latestKey(xml,now);
        assertNotNull(key);
        assertTrue(key.contains("s20263020559400")); // The 06:00:00 frame ends at 06:00:20, after now.
        assertNull(GlmEvents.latestKey("<Key>GLM-L2-LCFA/2026/399/06/OR_GLM-L2-LCFA_G19_s20263990600000_e20263990600200_c20263990600220.nc</Key>",now));
    }
}
