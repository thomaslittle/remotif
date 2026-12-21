package com.gathin.tvhome.design.widgets;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class DuotoneTest {

    // broadsheet.json photoDark / photoLight.
    private static final int INK = 0xFF17140F, PAPER = 0xFFEEE8DC;

    @Test
    public void endpointsAreTheTwoInks() {
        Duotone d = new Duotone(INK, PAPER, 0.45);
        assertEquals(INK, d.map(0xFF000000));
        assertEquals(PAPER, d.map(0xFFFFFFFF));
        // Saturated colours land between the inks, never outside them.
        int red = d.map(0xFFFF0000);
        for (int shift = 0; shift <= 16; shift += 8) {
            int c = (red >> shift) & 255;
            int lo = Math.min((INK >> shift) & 255, (PAPER >> shift) & 255);
            int hi = Math.max((INK >> shift) & 255, (PAPER >> shift) & 255);
            assertTrue(c >= lo && c <= hi);
        }
    }

    @Test
    public void contrastCurveKeepsMidtoneAndSpreadsQuarters() {
        Duotone linear = new Duotone(0xFF000000, 0xFFFFFFFF, 0);
        Duotone curved = new Duotone(0xFF000000, 0xFFFFFFFF, 0.45);
        int mid = 0xFF808080;
        assertEquals(linear.map(mid) & 255, curved.map(mid) & 255, 1);
        assertTrue((curved.map(0xFF404040) & 255) < (linear.map(0xFF404040) & 255));
        assertTrue((curved.map(0xFFC0C0C0) & 255) > (linear.map(0xFFC0C0C0) & 255));
    }

    @Test
    public void preservesAlphaAndIsMonotonic() {
        Duotone d = Duotone.grayscale();
        int[] px = {0x80FF8800, 0x00FFFFFF};
        d.apply(px);
        assertEquals(0x80, px[0] >>> 24);
        assertEquals(0, px[1] >>> 24);
        int prev = -1;
        for (int v = 0; v < 256; v++) {
            int out = d.map(0xFF000000 | (v << 16) | (v << 8) | v) & 255;
            assertTrue(out >= prev);
            prev = out;
        }
    }

    @Test
    public void creditLines() {
        assertEquals("Image: NASA/JPL-Caltech", Feeds.creditLine("NASA/JPL-Caltech"));
        assertEquals("© Jane Doe", Feeds.creditLine("© Jane Doe"));
        assertEquals("© Jane Doe", Feeds.creditLine("(c) Jane Doe"));
        assertEquals("Photo: AP", Feeds.creditLine("<span>Photo: AP</span>"));
        assertEquals("", Feeds.creditLine("  "));
        assertEquals("", Feeds.creditLine(null));
    }
}
