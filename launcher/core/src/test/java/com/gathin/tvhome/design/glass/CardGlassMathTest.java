package com.gathin.tvhome.design.glass;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import org.junit.jupiter.api.Test;

public final class CardGlassMathTest {
    private static void close(double expected, double actual) {
        assertTrue(Math.abs(expected - actual) < 0.0001, "expected " + expected + " got " + actual);
    }

    @Test public void opacityDefaultsAndBoundsAreExplicit() {
        close(1, CardGlassMath.bodyOpacity(1));
        close(0.2, CardGlassMath.bodyOpacity(0));
        close(1, CardGlassMath.bodyOpacity(4));
    }

    @Test public void bodyAlphaLeavesRgbAndForegroundInkAlone() {
        int body = 0xFF123456;
        assertEquals(0x80123456, CardGlassMath.bodyColor(body, 128f / 255f));
        assertEquals(0x00123456, CardGlassMath.bodyColor(body, 0f));
        assertEquals(0x33123456, CardGlassMath.bodyColor(0x66123456, 0.5f));
    }

    @Test public void blurIsBoundedAndScaledIntoTheSnapshot() {
        close(0, CardGlassMath.blur(-2));
        close(32, CardGlassMath.blur(99));
        close(5, CardGlassMath.nodeBlur(20f, 1920, 480));
        close(0.5, CardGlassMath.nodeBlur(0.1f, 1920, 480));
        close(0, CardGlassMath.nodeBlur(20f, 0, 480));
    }
}
