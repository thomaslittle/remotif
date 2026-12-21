package com.gathin.tvhome.design.audio;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import org.junit.jupiter.api.Test;

public final class AudioSpectrumMathTest {
    private static void close(double expected, double actual) {
        assertTrue(Math.abs(expected - actual) < 0.001, "expected " + expected + " got " + actual);
    }

    @Test public void silenceIsZeroAndRealWaveformIsNormalized() {
        byte[] silence = new byte[64];
        java.util.Arrays.fill(silence, (byte) 128);
        close(0, AudioSpectrumMath.rms(silence));
        close(0, AudioSpectrumMath.peak(silence));
        byte[] loud = new byte[64];
        java.util.Arrays.fill(loud, (byte) 255);
        assertTrue(AudioSpectrumMath.rms(loud) > 0.9);
        assertTrue(AudioSpectrumMath.peak(loud) > 0.99);
    }

    @Test public void fftProducesBoundedBandsAndHandlesMissingInput() {
        float[] empty = AudioSpectrumMath.bands(null, 16);
        assertEquals(16, empty.length);
        for (float band : empty) close(0, band);
        byte[] fft = new byte[2048];
        for (int i = 1; i < 1024; i++) {
            fft[2 * i] = (byte) (i % 127);
            fft[2 * i + 1] = (byte) ((i * 3) % 127);
        }
        float[] bands = AudioSpectrumMath.bands(fft, 8);
        assertEquals(8, bands.length);
        boolean nonZero = false;
        for (float band : bands) {
            assertTrue(band >= 0 && band <= 1);
            nonZero |= band > 0;
        }
        assertTrue(nonZero);
    }

    @Test public void statesAreHonestAboutConsentSilenceAndErrors() {
        assertEquals(AudioSpectrumMath.State.OFF,
                AudioSpectrumMath.state(false, true, true, 10, 0, null));
        assertEquals(AudioSpectrumMath.State.PERMISSION,
                AudioSpectrumMath.state(true, false, false, 0, 0, null));
        assertEquals(AudioSpectrumMath.State.UNAVAILABLE,
                AudioSpectrumMath.state(true, true, true, 10, 0, "Output audio unavailable"));
        assertEquals(AudioSpectrumMath.State.STARTING,
                AudioSpectrumMath.state(true, true, true, 0, 0, null));
        assertEquals(AudioSpectrumMath.State.LIVE,
                AudioSpectrumMath.state(true, true, true, 10, 100, null));
        assertEquals(AudioSpectrumMath.State.QUIET,
                AudioSpectrumMath.state(true, true, true, 10,
                        AudioSpectrumMath.QUIET_AFTER_MS, null));
    }

    @Test public void smoothingAndSensitivityStayBounded() {
        float[] current = {0f, 0.5f};
        float[] target = {1f, 1f};
        float[] eased = AudioSpectrumMath.smooth(current, target, 0.65f, 0.033f);
        assertTrue(eased[0] > 0 && eased[0] < 1);
        assertTrue(eased[1] > 0.5f && eased[1] < 1);
        float[] amplified = AudioSpectrumMath.amplify(new float[]{0.8f, 0.5f}, 4f);
        assertEquals(1f, amplified[0], 0.0001f);
        assertEquals(1f, amplified[1], 0.0001f);
        float[] resampled = AudioSpectrumMath.resample(new float[]{0.1f, 0.9f}, 4);
        assertEquals(4, resampled.length);
    }
}
