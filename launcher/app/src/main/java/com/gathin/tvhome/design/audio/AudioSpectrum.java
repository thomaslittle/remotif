package com.gathin.tvhome.design.audio;

import android.Manifest;
import android.content.Context;
import android.content.pm.PackageManager;
import android.media.audiofx.Visualizer;
import android.os.SystemClock;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;

/**
 * One shared output-mix Visualizer for design widgets. It never opens a microphone, never saves
 * audio, and never asks for consent itself. A widget holds a Handle only while it is enabled and
 * visible; the last handle releases the effect. The TV only declares RECORD_AUDIO; the person
 * grants it explicitly in Remotif's panel or Android settings.
 */
public final class AudioSpectrum {
    private static final int BANDS = AudioSpectrumMath.BANDS;
    private static final Object LOCK = new Object();

    public static final class Snapshot {
        public final AudioSpectrumMath.State state;
        public final float level;
        public final float[] bands;
        public final long frames;
        public final long checkedAt;
        public final String detail;

        Snapshot(AudioSpectrumMath.State state, float level, float[] bands, long frames,
                 long checkedAt, String detail) {
            this.state = state;
            this.level = level;
            this.bands = bands;
            this.frames = frames;
            this.checkedAt = checkedAt;
            this.detail = detail;
        }

        public boolean active() {
            return state == AudioSpectrumMath.State.LIVE;
        }
    }

    public static final class Handle {
        private boolean closed;

        public void close() {
            synchronized (LOCK) {
                if (closed) return;
                closed = true;
                handles--;
                if (handles <= 0) {
                    handles = 0;
                    stopLocked(true);
                }
            }
        }
    }

    private static Context context;
    private static int handles;
    private static Visualizer visualizer;
    private static boolean running;
    private static long frames;
    private static long startedAt;
    private static long lastSignalAt;
    private static String error;
    private static Snapshot snapshot = off();

    private AudioSpectrum() {}

    public static boolean permissionGranted(Context value) {
        return value != null && value.checkSelfPermission(Manifest.permission.RECORD_AUDIO)
                == PackageManager.PERMISSION_GRANTED;
    }

    /** Opens the shared effect only for the first visible widget. Never requests permission. */
    public static Handle acquire(Context value) {
        synchronized (LOCK) {
            if (context == null && value != null) context = value.getApplicationContext();
            handles++;
            if (handles == 1) startLocked();
            return new Handle();
        }
    }

    /** Re-checks consent and retries a previously unavailable effect; cheap enough for ~1 Hz. */
    public static void recheck() {
        synchronized (LOCK) {
            if (handles <= 0 || context == null) return;
            boolean allowed = permissionGranted(context);
            if (!allowed && visualizer != null) stopLocked(false);
            if (allowed && visualizer == null) startLocked();
        }
    }

    public static Snapshot snapshot() {
        synchronized (LOCK) {
            long now = SystemClock.elapsedRealtime();
            long silent = frames == 0 ? 0 : now - Math.max(lastSignalAt, startedAt);
            AudioSpectrumMath.State state = AudioSpectrumMath.state(
                    handles > 0, permissionGranted(context), visualizer != null, frames, silent, error);
            if (state != snapshot.state) {
                snapshot = new Snapshot(state, state == AudioSpectrumMath.State.LIVE ? snapshot.level : 0f,
                        state == AudioSpectrumMath.State.LIVE ? snapshot.bands : new float[BANDS],
                        frames, now, error);
            }
            return snapshot;
        }
    }

    /** Sanitized values for an optional canvas binding; no raw waveform is exposed. */
    public static JsonObject json() {
        Snapshot now = snapshot();
        JsonObject out = new JsonObject();
        out.addProperty("level", now.level);
        out.addProperty("state", now.state.name().toLowerCase(java.util.Locale.ROOT));
        out.addProperty("active", now.active());
        out.addProperty("frames", now.frames);
        JsonArray bands = new JsonArray();
        for (float band : now.bands) bands.add(band);
        out.add("bands", bands);
        return out;
    }

    private static void startLocked() {
        if (handles <= 0 || context == null) return;
        frames = 0;
        startedAt = SystemClock.elapsedRealtime();
        lastSignalAt = startedAt;
        if (!permissionGranted(context)) {
            error = "Enable output audio in Remotif settings";
            snapshot = new Snapshot(AudioSpectrumMath.State.PERMISSION, 0f, new float[BANDS],
                    0, startedAt, error);
            return;
        }
        try {
            Visualizer next = new Visualizer(0);
            int[] range = Visualizer.getCaptureSizeRange();
            next.setCaptureSize(Math.min(1024, range[1]));
            next.setDataCaptureListener(new Visualizer.OnDataCaptureListener() {
                @Override public void onWaveFormDataCapture(Visualizer v, byte[] wave, int rate) {
                    publish(wave, null);
                }
                @Override public void onFftDataCapture(Visualizer v, byte[] fft, int rate) {
                    publish(null, fft);
                }
            }, Math.min(10_000, Math.max(1, Visualizer.getMaxCaptureRate() / 2)), true, true);
            int result = next.setEnabled(true);
            if (result != Visualizer.SUCCESS) {
                next.release();
                throw new IllegalStateException("Visualizer error " + result);
            }
            visualizer = next;
            running = true;
            error = null;
            snapshot = new Snapshot(AudioSpectrumMath.State.STARTING, 0f, new float[BANDS], 0,
                    startedAt, null);
        } catch (Throwable failure) {
            visualizer = null;
            running = false;
            error = "Output audio unavailable";
            snapshot = new Snapshot(AudioSpectrumMath.State.UNAVAILABLE, 0f, new float[BANDS], 0,
                    SystemClock.elapsedRealtime(), error);
        }
    }

    private static void publish(byte[] wave, byte[] fft) {
        synchronized (LOCK) {
            if (!running) return;
            long now = SystemClock.elapsedRealtime();
            if (wave != null) {
                float level = AudioSpectrumMath.rms(wave);
                frames++;
                if (level >= AudioSpectrumMath.LIVE_FLOOR) lastSignalAt = now;
                float[] bands = snapshot.bands;
                snapshot = new Snapshot(snapshot.state, level, bands, frames, now, null);
            }
            if (fft != null) {
                float[] bands = AudioSpectrumMath.bands(fft, BANDS);
                snapshot = new Snapshot(snapshot.state, snapshot.level, bands, frames, now, null);
            }
            long silent = now - Math.max(lastSignalAt, startedAt);
            AudioSpectrumMath.State state = AudioSpectrumMath.state(true,
                    permissionGranted(context), visualizer != null, frames, silent, error);
            snapshot = new Snapshot(state,
                    state == AudioSpectrumMath.State.LIVE ? snapshot.level : 0f,
                    state == AudioSpectrumMath.State.LIVE ? snapshot.bands : new float[BANDS],
                    frames, now, error);
        }
    }

    private static void stopLocked(boolean clearContext) {
        running = false;
        frames = 0;
        if (visualizer != null) {
            try { visualizer.setEnabled(false); } catch (Throwable ignored) { }
            try { visualizer.release(); } catch (Throwable ignored) { }
            visualizer = null;
        }
        error = null;
        snapshot = off();
        if (clearContext) context = null;
    }

    private static Snapshot off() {
        return new Snapshot(AudioSpectrumMath.State.OFF, 0f, new float[BANDS], 0,
                SystemClock.elapsedRealtime(), null);
    }
}
