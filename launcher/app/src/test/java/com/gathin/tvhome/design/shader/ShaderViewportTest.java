package com.gathin.tvhome.design.shader;

import static org.junit.Assert.assertEquals;

import org.junit.Test;

public class ShaderViewportTest {
    @Test
    public void destinationAlwaysWinsOverHistoricalDesignSize() {
        assertEquals(0, ShaderViewport.fullBleed(640, 360)[0]);
        assertEquals(640, ShaderViewport.fullBleed(640, 360)[2]);
        assertEquals(360, ShaderViewport.fullBleed(640, 360)[3]);

        int[] hd = ShaderViewport.fullBleed(1920, 1080);
        assertEquals(0, hd[0]);
        assertEquals(0, hd[1]);
        assertEquals(1920, hd[2]);
        assertEquals(1080, hd[3]);

        int[] uhd = ShaderViewport.fullBleed(3840, 2160);
        assertEquals(3840, uhd[2]);
        assertEquals(2160, uhd[3]);
    }

    @Test
    public void zeroDestinationNeverCreatesAZeroViewport() {
        int[] viewport = ShaderViewport.fullBleed(0, 0);
        assertEquals(0, viewport[0]);
        assertEquals(0, viewport[1]);
        assertEquals(1, viewport[2]);
        assertEquals(1, viewport[3]);
    }

    @Test
    public void internalTargetsKeepTheirOwnSize() {
        int[] viewport = ShaderViewport.target(640, 360);
        assertEquals(640, viewport[2]);
        assertEquals(360, viewport[3]);
    }
}
