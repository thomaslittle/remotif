package com.gathin.tvhome.design.widgets;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class ColorsTest {
    @Test
    public void mixesChannelsAndAlpha() {
        assertEquals(0xFF808080, Colors.mix(0xFF000000, 0xFFFFFFFF, 0.5f));
        assertEquals(0x80FFFFFF, Colors.mix(0x00FFFFFF, 0xFFFFFFFF, 0.5f));
        assertEquals(0xFF123456, Colors.mix(0xFF123456, 0xFFABCDEF, 0f));
        assertEquals(0xFFABCDEF, Colors.mix(0xFF123456, 0xFFABCDEF, 1f));
    }

    @Test
    public void contrastFollowsWcag() {
        assertEquals(21.0, Colors.contrast(0xFF000000, 0xFFFFFFFF), 0.01);
        assertEquals(1.0, Colors.contrast(0xFF777777, 0xFF777777), 0.01);
    }

    @Test
    public void swatchInkIsLegible() {
        int blue = 0xFF2F5DA8, yellow = 0xFFF2B33D, red = 0xFFD94F30, cream = 0xFFF1E9DA;
        // Dark ink on blue is too weak, so cream wins; yellow and cream take the dark ink.
        assertEquals(0xFFF4EEE2, Colors.legibleInk(blue, 0xFF211F1B));
        assertEquals(0xFF211F1B, Colors.legibleInk(yellow, 0xFF211F1B));
        assertEquals(0xFF211F1B, Colors.legibleInk(cream, 0xFF211F1B));
        assertTrue(Colors.contrast(red, Colors.bestInk(red, 0xFF16140F, 0xFFF4EEE2)) >= 3.0);
    }

    @Test
    public void alphaHelpers() {
        assertEquals(0x33FFFFFF, Colors.withAlpha(0xFFFFFFFF, 0x33));
        assertEquals(0x40000000, Colors.fade(0x80000000, 0.5f));
        assertEquals(0x80FFFFFF, Colors.lift(0x80FFFFFF, 0.5f));
    }
}
