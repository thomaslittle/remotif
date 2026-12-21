package com.gathin.tvhome.design.audio;

/**
 * Pure level/spectrum math shared by the TV renderer and JVM tests. It never touches Android
 * audio APIs and never sees raw audio outside the callback arrays.
 */
public final class AudioSpectrumMath {
    public static final int BANDS = 16;
    public static final long QUIET_AFTER_MS = 1_200;
    public static final float LIVE_FLOOR = 0.008f;

    public enum State { OFF, PERMISSION, STARTING, LIVE, QUIET, UNAVAILABLE }

    private AudioSpectrumMath() {}

    /** Root-mean-square of Visualizer's unsigned 8-bit waveform, normalized to 0..1. */
    public static float rms(byte[] wave) {
        if (wave == null || wave.length == 0) return 0f;
        double sum = 0;
        for (byte b : wave) {
            int sample = (b & 0xff) - 128;
            sum += (double) sample * sample;
        }
        return (float) Math.min(1d, Math.sqrt(sum / wave.length) / 128d);
    }

    /** Peak magnitude of Visualizer's unsigned 8-bit waveform, normalized to 0..1. */
    public static float peak(byte[] wave) {
        if (wave == null) return 0f;
        int peak = 0;
        for (byte b : wave) peak = Math.max(peak, Math.abs((b & 0xff) - 128));
        return Math.min(1f, peak / 128f);
    }

    /**
     * Log-spaced band energies from Visualizer's packed real/imaginary FFT. Each band is a
     * normalized sum (0..1-ish) and is clamped so a loud track cannot produce NaN or infinities.
     */
    public static float[] bands(byte[] fft, int count) {
        int n = Math.max(1, count);
        float[] out = new float[n];
        if (fft == null || fft.length < 4) return out;
        int bins = fft.length / 2;
        double[] sums = new double[n];
        for (int i = 1; i < bins; i++) {
            int re = fft[2 * i];
            int im = fft[2 * i + 1];
            double magnitude = Math.hypot(re, im);
            int band = Math.min(n - 1, (int) (Math.log((double) i) / Math.log(bins) * n));
            sums[band] += magnitude;
        }
        // A fixed scale keeps quiet and loud passages comparable across frames/widgets.
        for (int i = 0; i < n; i++) {
            out[i] = (float) Math.max(0d, Math.min(1d, sums[i] / (bins * 24d)));
        }
        return out;
    }

    /** Time-based exponential smoothing; {@code smoothing} is 0 (instant) .. 0.95 (slow). */
    public static float[] smooth(float[] current, float[] target, float smoothing, float dtSeconds) {
        int n = Math.max(current == null ? 0 : current.length, target == null ? 0 : target.length);
        float[] out = new float[n];
        float s = Math.max(0f, Math.min(0.95f, smoothing));
        float step = (float) (1d - Math.exp(-Math.max(0f, dtSeconds) * (1f - s) * 60d));
        for (int i = 0; i < n; i++) {
            float from = current != null && i < current.length ? current[i] : 0f;
            float to = target != null && i < target.length ? target[i] : 0f;
            out[i] = from + (to - from) * step;
        }
        return out;
    }

    /** Resamples the source's 16 bands into the authored number of bars. */
    public static float[] resample(float[] source, int count) {
        int n = Math.max(1, count);
        float[] out = new float[n];
        if (source == null || source.length == 0) return out;
        for (int i = 0; i < n; i++) {
            int at = (int) Math.min(source.length - 1, (long) i * source.length / n);
            out[i] = Math.max(0f, Math.min(1f, source[at]));
        }
        return out;
    }

    /** Clamp after applying authored sensitivity; never lets a bar exceed the widget. */
    public static float[] amplify(float[] source, float sensitivity) {
        if (source == null) return new float[0];
        float[] out = new float[source.length];
        float gain = Math.max(0.25f, Math.min(4f, sensitivity));
        for (int i = 0; i < source.length; i++) {
            out[i] = Math.max(0f, Math.min(1f, source[i] * gain));
        }
        return out;
    }

    public static State state(boolean enabled, boolean permission, boolean running, long frames,
                              long silentMs, String error) {
        if (!enabled) return State.OFF;
        if (!permission) return State.PERMISSION;
        if (error != null && !error.isEmpty()) return State.UNAVAILABLE;
        if (!running) return State.UNAVAILABLE;
        if (frames <= 0) return State.STARTING;
        if (silentMs >= QUIET_AFTER_MS) return State.QUIET;
        return State.LIVE;
    }

    /** Human-readable, non-alarming state for the widget and the canvas binding. */
    public static String label(State state) {
        return switch (state) {
            case OFF -> "Audio reaction off";
            case PERMISSION -> "Audio permission needed";
            case STARTING -> "Waiting for audio";
            case LIVE -> "Live";
            case QUIET -> "Quiet / paused";
            case UNAVAILABLE -> "Output audio unavailable";
        };
    }
}
