package com.gathin.tvhome.design.shader;

import android.content.res.AssetManager;
import android.opengl.GLES20;
import android.util.Log;

import java.util.Arrays;
import java.util.Locale;

/**
 * Renders the design's real-time shader scene. The base layer is the ported shaders.com "Blob"
 * background: the source component is a TS shader graph (packages/core/src/shaders/Blob); its
 * wobble schedules, soft-disc mask, dome normal, specular lobe and two drift fills are
 * transcribed one-to-one in {@code assets/shader/blob.frag}.
 *
 * <p>Two blob instances are composited over a fixed midnight gradient: a large teal body and a
 * smaller magenta one. The result is a soft, slow aurora that never competes with the crisp
 * native widget text above it. Rendering is one fullscreen triangle at 640×360, upscaled by the
 * TextureView; the whole layer pauses with the host.
 *
 * <p>When {@link ShaderConfig#glitch} is set, the blob is drawn into an offscreen texture and
 * {@link GlitchPass} composites it through the ported shaders.com "Glitch" filter. Bursts are
 * scheduled here — one short, decaying burst every {@code intervalMs} (never closer than 3 s) —
 * rather than by the component's own hash clock, so the TV shows an occasional tear instead of
 * continuous corruption.
 */
final class ShaderRenderer {
    private static final String TAG = "ShaderGL";
    private static final int WIDTH = 640;
    private static final int HEIGHT = 360;
    /** First burst delay after the layer starts; the calm lead-in is deliberate. */
    private static final long FIRST_BURST_NANOS = 1_400_000_000L;

    /** What the owning layer does with the renderer's measurements and errors. */
    interface Host {
        /** Every 180 frames: mean and 95th percentile frame time in milliseconds. */
        void stats(float avgMs, float p95Ms, int frames, boolean video);

        /** The scene could not start or died; {@code message} is the compile or decoder log. */
        void error(String message);
    }

    private static final String[] PARAM_NAMES = {"uP0", "uP1", "uP2", "uP3", "uP4", "uP5", "uP6", "uP7"};

    private final ShaderConfig config;
    private final AssetManager assets;
    private final java.io.File mediaDir;
    private final Host host;
    private final int layerId;
    private final Runnable ready;
    private final Runnable failed;
    private VideoTexture videoTex;

    private GlUtil.Program program;
    private GlitchPass glitch;
    private AtmosGlass atmosGlass;
    private int skyFrame;
    private int vbo;
    private boolean started;
    private boolean failedOnce;
    private boolean reportedFirst;
    private long lastNanos;
    private float time;
    private float intro;
    private float focusX, focusY;
    private float focusTargetX, focusTargetY;

    /**
     * Size of the EGL window surface every pass must cover. It is not always the design's
     * 640x360: TextureView can re-create its layer at the view size (observed after screen
     * off/on), so the destination is read from EGL each frame instead of assumed.
     */
    private int destWidth = WIDTH;
    private int destHeight = HEIGHT;

    // Glitch burst envelope. Deterministic per session; the seed advances every burst so two
    // bursts never tear the same way.
    private long nextBurstNanos;
    private long burstStartNanos = -1;
    private float burstSeed;
    private int burstCount;
    private int seedState = 0x9E3779B9;
    private float peakBurst;

    // atmos: live targets from the host, eased values the shader sees, and the lightning schedule.
    private volatile Atmosphere atmosphere;
    private boolean atmosEased;
    private float aCloud, aRain, aSnow, aFog, aDay, aSeason, aStorm, aWind, aGust, aHail;
    private long nextStrikeNanos;
    private long strikeStartNanos = -1;
    private float boltSeed;

    private final float[] frameMs = new float[180];
    private int frameIndex;

    ShaderRenderer(AssetManager assets, java.io.File mediaDir, Host host, ShaderConfig config,
                   int layerId, Runnable ready, Runnable failed) {
        this.mediaDir = mediaDir;
        this.host = host;
        this.assets = assets;
        this.config = config;
        this.layerId = layerId;
        this.ready = ready;
        this.failed = failed;
    }

    void onSurfaceCreated(boolean es3) {
        if (failedOnce) return;
        try {
            Log.i(TAG, "#" + layerId + " GLES " + GLES20.glGetString(GLES20.GL_VERSION) + " / "
                    + GLES20.glGetString(GLES20.GL_RENDERER));
            if (programmable()) {
                String body = ShaderConfig.CUSTOM.equals(config.scene) ? config.source
                        : GlUtil.read(assets, "shader/" + config.scene + ".frag");
                if (config.video != null) {
                    java.io.File file = new java.io.File(mediaDir, config.video + ".mp4");
                    videoTex = VideoTexture.openFile(file);
                    if (videoTex == null) {
                        throw new IllegalStateException("video " + config.video + " is not staged or cannot be decoded ("
                                + file.getName() + ")");
                    }
                    videoTex.play(true);
                }
                program = GlUtil.Program.buildCustom(assets, config.scene, es3, body, config.video != null);
            } else {
                program = GlUtil.Program.build(assets, config.scene, es3,
                        "blob.vert", config.scene + ".frag", new String[]{"aPos"});
            }
            vbo = GlUtil.buffer(new float[]{
                    -1f, -1f,
                    3f, -1f,
                    -1f, 3f
            });
            GLES20.glDisable(GLES20.GL_DEPTH_TEST);
            GLES20.glDisable(GLES20.GL_BLEND);
            GLES20.glDisable(GLES20.GL_CULL_FACE);
            GLES20.glDisable(GLES20.GL_DITHER);
            GLES20.glClearColor(0.016f, 0.024f, 0.047f, 1f);
            if (ShaderConfig.ATMOS.equals(config.scene)) {
                atmosGlass = new AtmosGlass(WIDTH, HEIGHT, cityPlates(config.backdrop));
                plateCached = false;
                if (!atmosGlass.prepare(assets, es3, vbo)) atmosGlass = null;
            }
            if (config.glitch != null) {
                glitch = new GlitchPass(config.glitch, WIDTH, HEIGHT);
                if (!glitch.prepare(assets, es3, vbo)) glitch = null;
            }
            started = true;
            lastNanos = System.nanoTime();
            nextBurstNanos = lastNanos + FIRST_BURST_NANOS;
        } catch (RuntimeException | OutOfMemoryError err) {
            Log.e(TAG, "shader scene unavailable", err);
            host.error(String.valueOf(err.getMessage()));
            fail();
        }
    }

    void onDestinationSize(int width, int height) {
        if (width <= 0 || height <= 0) return;
        if (width == destWidth && height == destHeight) return;
        destWidth = width;
        destHeight = height;
        if (started) {
            Log.i(TAG, "#" + layerId + " destination " + width + "x" + height
                    + " · scene " + WIDTH + "x" + HEIGHT);
        }
    }

    void onDrawFrame() {
        if (!started || failedOnce) return;
        long now = System.nanoTime();
        float dt = Math.min(0.1f, Math.max(0f, (now - lastNanos) / 1_000_000_000f));
        lastNanos = now;
        time += dt * config.speed * (config.reducedMotion ? 0.16f : 1f);
        intro = Math.min(1f, intro + dt / 1.2f);
        if (!config.reducedMotion) {
            float k = Math.min(1f, dt * 2.6f);
            focusX += (focusTargetX - focusX) * k;
            focusY += (focusTargetY - focusY) * k;
        }
        float burst = glitchEnvelope(now);
        if (ShaderConfig.ATMOS.equals(config.scene)) stepAtmosphere(dt, now);

        try {
            if (atmosGlass != null) {
                // The soft sky drifts slowly: refresh half of it per frame (all of it while lightning
                // flashes), so it updates at 30 Hz at an even per-frame cost. The detail pass, which
                // carries all fast motion, draws every frame.
                atmosGlass.beginScene(lastFlash > 0.001f || skyFrame < 2 ? -1 : skyFrame & 1);
                skyFrame++;
                drawScene();
                atmosGlass.endScene();
                float wet = aRain * (1f - aSnow);
                atmosGlass.updateVideo(wet > 0.02f);
                drawGlass(atmosGlass.bindDetail(), wet);
                atmosGlass.draw();
                if (atmosGlass.hasPlate() && plateDirty()) {
                    drawGlass(atmosGlass.bindPlate(), wet);
                    atmosGlass.draw();
                }
                drawGlass(atmosGlass.bindFinal(destWidth, destHeight), wet);
                atmosGlass.draw();
            } else if (glitch != null) {
                glitch.beginScene();
                drawScene();
                glitch.composite(time, burst, burstSeed, destWidth, destHeight);
            } else {
                // Direct path: the window surface is the only destination, and it is cleared
                // edge to edge at its real size. One authority, every frame.
                GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, 0);
                GLES20.glDisable(GLES20.GL_SCISSOR_TEST);
                int[] viewport = ShaderViewport.fullBleed(destWidth, destHeight);
                GLES20.glViewport(viewport[0], viewport[1], viewport[2], viewport[3]);
                GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT);
                drawScene();
            }
        } catch (RuntimeException | OutOfMemoryError err) {
            Log.e(TAG, "shader frame failed", err);
            host.error("frame failed: " + err);
            fail();
            return;
        }

        if (!reportedFirst) {
            reportedFirst = true;
            ready.run();
            Log.i(TAG, "#" + layerId + " first frame · scene " + WIDTH + "x" + HEIGHT
                    + " · dest " + destWidth + "x" + destHeight
                    + " · speed " + config.speed
                    + " · reduced " + config.reducedMotion
                    + " · shader " + (glitch != null ? "glitch" : config.scene));
        }
        record(dt, burst);
    }

    private boolean programmable() {
        return ShaderConfig.CUSTOM.equals(config.scene) || ShaderConfig.VIDEO.equals(config.scene);
    }

    /** Pauses or resumes the staged video together with the layer. */
    void pauseVideo(boolean paused) {
        VideoTexture v = videoTex;
        if (v != null) v.play(!paused);
    }

    private void drawScene() {
        program.use();
        program.set1f("uTime", time);
        program.set1f("uIntro", intro);
        program.set1f("uAspect", WIDTH / (float) HEIGHT);
        program.set1f("uSoftness", config.softness);
        program.set1f("uDeformation", config.deformation);
        program.set1f("uIntensity", config.intensity);
        program.set2f("uFocus", config.reducedMotion ? 0f : focusX,
                config.reducedMotion ? 0f : focusY);
        setColor("uColA1", config.colorA1);
        setColor("uColA2", config.colorA2);
        setColor("uColB1", config.colorB1);
        setColor("uColB2", config.colorB2);
        setColor("uHighlight", config.highlight);
        setColor("uBgTop", config.bgTop);
        setColor("uBgBottom", config.bgBottom);
        for (int i = 0; i < PARAM_NAMES.length; i++) program.set1f(PARAM_NAMES[i], config.params[i]);
        if (programmable()) {
            program.set1f("uLoop", config.loopSeconds);
            VideoTexture v = videoTex;
            if (v != null) {
                v.update();
                GLES20.glActiveTexture(GLES20.GL_TEXTURE0);
                GLES20.glBindTexture(android.opengl.GLES11Ext.GL_TEXTURE_EXTERNAL_OES, v.texture());
                program.set1i("uVideo", 0);
                program.setMatrix4("uVideoT", v.transform);
                program.set2f("uVideoSize", Math.max(1, v.width), Math.max(1, v.height));
            }
        }
        if (ShaderConfig.ATMOS.equals(config.scene)) {
            program.set4f("uWeather", aCloud, aRain, aSnow, aFog);
            program.set4f("uSky", aDay, aSeason, lastFlash, boltSeed);
            // Seasonal motes read as dust on a photograph, so a city keeps them off.
            program.set1f("uMotes", atmosGlass != null && atmosGlass.hasPlate() ? 0f : config.motes);
            program.set1f("uDetail", atmosGlass != null ? 1f : 0f);
            // A photographic city replaces the sky; the procedural city is only the no-detail fallback.
            program.set1f("uPlateMode", atmosGlass != null && atmosGlass.hasPlate() ? 1f : 0f);
            program.set1f("uBackdrop", atmosGlass != null ? 0f : config.backdrop);
        }

        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, vbo);
        GLES20.glEnableVertexAttribArray(0);
        GLES20.glVertexAttribPointer(0, 2, GLES20.GL_FLOAT, false, 8, 0);
        GLES20.glDrawArrays(GLES20.GL_TRIANGLES, 0, 3);
        GLES20.glDisableVertexAttribArray(0);
        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, 0);
    }

    /**
     * 0..1 burst envelope: ~20 ms attack, then an exponential decay across {@code burstMs}.
     * The interval is jittered ±15% so the rhythm never feels mechanical, and it can never be
     * shorter than the 3 s floor {@link ShaderConfig} enforces.
     */
    private float glitchEnvelope(long now) {
        ShaderConfig.Glitch g = config.glitch;
        if (g == null) return 0f;
        if (now >= nextBurstNanos) {
            burstStartNanos = now;
            burstSeed = nextSeed();
            long interval = (long) (g.intervalMs * 1_000_000.0 * (0.85 + 0.30 * nextSeed() / 1000.0));
            nextBurstNanos = now + interval;
            burstCount++;
            if (burstCount == 1) {
                Log.i(TAG, "#" + layerId + " glitch burst #1 seed="
                        + String.format(Locale.US, "%.0f", burstSeed)
                        + " · every " + g.intervalMs + "ms · " + g.burstMs + "ms");
            } else {
                Log.d(TAG, "#" + layerId + " glitch burst #" + burstCount);
            }
        }
        if (burstStartNanos < 0) return 0f;
        long since = now - burstStartNanos;
        long length = g.burstMs * 1_000_000L;
        if (since < 0 || since >= length) return 0f;
        float x = since / (float) length;
        float attack = Math.min(1f, x / 0.12f);
        float decay = (float) Math.exp(-3.2f * Math.max(0f, x - 0.18f));
        return Math.min(1f, attack * decay);
    }

    /** LCG in [0, 1000); cheap, deterministic per session and never on the UI thread. */
    private float nextSeed() {
        seedState = seedState * 1664525 + 1013904223;
        return ((seedState >>> 8) & 0xFFFF) / 65_536f * 1000f;
    }

    /** Uniforms for the atmos detail pass, from the same eased state the sky sees. */
    private void drawGlass(GlUtil.Program glass, float wet) {
        Atmosphere a = atmosphere;
        glass.set1f("uWet", wet);
        glass.set1f("uTime", time);
        glass.set1f("uIntro", intro);
        glass.set1f("uAspect", WIDTH / (float) HEIGHT);
        glass.set1f("uIntensity", config.intensity);
        glass.set2f("uFocus", config.reducedMotion ? 0f : focusX, config.reducedMotion ? 0f : focusY);
        glass.set4f("uWeather", aCloud, aRain, aSnow, aFog);
        glass.set4f("uSky", aDay, aSeason, lastFlash, boltSeed);
        // Gusts breathe on a slow, irregular cycle between the sustained wind and the gust speed.
        float swell = (float) (0.5 + 0.35 * Math.sin(time * 0.37) + 0.15 * Math.sin(time * 1.13 + 1.7));
        float gustNow = aWind + (aGust - aWind) * Math.max(0f, Math.min(1f, swell));
        glass.set4f("uWind", aWind, gustNow, aHail,
                atmosGlass != null && atmosGlass.hasPlate() ? 0f : config.motes);
        glass.set4f("uMoon", a == null ? 0.5f : a.moonCycle, a == null ? 1f : a.moonLit,
                config.seasonal ? 1f : 0f, config.reducedMotion ? 1f : 0f);
        float[] h = config.highlight;
        glass.set3f("uHighlight", h[0], h[1], h[2]);
        glass.set1f("uPlateMix", plateMix);
        glass.set2f("uShade", config.shadeX, config.shadeY);
    }

    /**
     * Day and night stills for a design's {@code backdrop}: {@code city} is
     * Düsseldorf's Medienhafen by day and Shanghai's Pudong by night; {@code neon} stays on Pudong.
     */
    static String[] cityPlates(int backdrop) {
        if (backdrop == 1) return new String[]{"atmos/city-day.jpg", "atmos/city-night.jpg"};
        if (backdrop == 2) return new String[]{"atmos/city-night.jpg", "atmos/city-night.jpg"};
        return null;
    }

    /** New live conditions from the host; the GL thread eases toward them. */
    void atmosphere(Atmosphere next) {
        atmosphere = next;
    }

    private float lastFlash;
    /** 0 night still .. 1 day still. */
    private float plateMix;
    /** What the cached city was last graded with: weather, daylight, mix, focus and flash. */
    private final float[] plateKey = new float[9];
    private boolean plateCached;

    private boolean dayStill() {
        AtmosGlass glass = atmosGlass;
        return glass != null && glass.hasDayStill();
    }

    /** True when the city grade's inputs moved enough to show; then remembers them. */
    private boolean plateDirty() {
        float fx = config.reducedMotion ? 0f : focusX, fy = config.reducedMotion ? 0f : focusY;
        float[] now = {aCloud, aRain, aSnow, aFog, aDay, plateMix, fx, fy, lastFlash};
        boolean dirty = !plateCached;
        for (int i = 0; i < now.length && !dirty; i++) {
            // Focus parallax must move smoothly (1/4000 of the plate is under a pixel); the
            // grade inputs only need to land within a 1/512 step.
            float tolerance = i == 6 || i == 7 ? 0.00025f : 0.002f;
            dirty = Math.abs(now[i] - plateKey[i]) > tolerance;
        }
        if (dirty) {
            System.arraycopy(now, 0, plateKey, 0, now.length);
            plateCached = true;
        }
        return dirty;
    }
    /** Daylight above which the day still shows (the sun about 4 degrees up). */
    private static final float PLATE_DAY = 0.09f;

    /**
     * Eases toward the latest conditions (weather cross-fades over about three seconds, daylight
     * over about ten) and returns the lightning envelope. Strikes come only in a storm, at least
     * six seconds apart, as a bright double flicker with a slow decay: no strobing. Reduced
     * motion removes lightning entirely.
     */
    private float stepAtmosphere(float dt, long now) {
        Atmosphere a = atmosphere;
        if (a == null) {
            lastFlash = 0f;
            return 0f;
        }
        float storm = a.storm ? 1f : 0f;
        if (!atmosEased) {
            atmosEased = true;
            aCloud = a.cloud; aRain = a.rain; aSnow = a.snow; aFog = a.fog;
            aDay = a.daylight; aSeason = a.season; aStorm = storm;
            plateMix = a.daylight > PLATE_DAY && dayStill() ? 1f : 0f;
            aWind = a.wind; aGust = a.gust; aHail = a.hail ? 1f : 0f;
            nextStrikeNanos = now + 2_500_000_000L;
        } else {
            float k = 1f - (float) Math.exp(-dt / 1.1f);
            float kd = 1f - (float) Math.exp(-dt / 3.5f);
            aCloud += (a.cloud - aCloud) * k;
            aRain += (a.rain - aRain) * k;
            aSnow += (a.snow - aSnow) * k;
            aFog += (a.fog - aFog) * k;
            aStorm += (storm - aStorm) * k;
            aWind += (a.wind - aWind) * k;
            aGust += (a.gust - aGust) * k;
            aHail += ((a.hail ? 1f : 0f) - aHail) * k;
            aDay += (a.daylight - aDay) * kd;
            aSeason = a.season;
            // Day and night are different photographs: switch once the sun clears the horizon,
            // as one four-second crossfade rather than a long double exposure through dusk.
            float plateTarget = aDay > PLATE_DAY && dayStill() ? 1f : 0f;
            float step = dt / 4f;
            plateMix += Math.max(-step, Math.min(step, plateTarget - plateMix));
        }
        float flash = 0f;
        if (!config.reducedMotion && aStorm > 0.5f) {
            if (strikeStartNanos < 0 && now >= nextStrikeNanos) {
                strikeStartNanos = now;
                boltSeed = nextSeed() / 1000f;
                nextStrikeNanos = now + 6_000_000_000L + (long) (nextSeed() * 10_000_000L);
            }
            if (strikeStartNanos >= 0) {
                float s = (now - strikeStartNanos) / 1_000_000_000f;
                float first = s < 0.03f ? s / 0.03f : (float) Math.exp(-(s - 0.03f) / 0.07f);
                float second = s < 0.16f ? 0f : 0.75f * (s < 0.19f ? (s - 0.16f) / 0.03f
                        : (float) Math.exp(-(s - 0.19f) / 0.35f));
                flash = Math.min(1f, first + second);
                if (s > 1.6f) strikeStartNanos = -1;
            }
        }
        lastFlash = flash;
        return flash;
    }

    void focus(float nx, float ny) {
        if (config.reducedMotion) return;
        focusTargetX = (nx - 0.5f) * 0.9f;
        focusTargetY = (ny - 0.5f) * 0.9f;
    }

    private void setColor(String name, float[] color) {
        program.set3f(name, color[0], color[1], color[2]);
    }

    /** A measuring window closes after 180 frames or two seconds, so a very slow shader is still judged. */
    private long windowStart;

    private void record(float dt, float burst) {
        if (burst > peakBurst) peakBurst = burst;
        long now = System.nanoTime();
        if (windowStart == 0) windowStart = now;
        frameMs[frameIndex++] = dt * 1000f;
        boolean full = frameIndex >= frameMs.length;
        boolean timed = now - windowStart > 2_000_000_000L && frameIndex >= 6;
        if (!full && !timed) return;
        int n = frameIndex;
        float[] sorted = Arrays.copyOf(frameMs, n);
        Arrays.sort(sorted);
        float sum = 0f;
        for (int i = 0; i < n; i++) sum += frameMs[i];
        float avg = sum / n;
        float p95 = sorted[Math.max(0, (int) (n * 0.95f) - 1)];
        Log.i(TAG, String.format(Locale.US,
                "#%d frames=%d avg=%.1fms p95=%.1fms max=%.1fms fps=%.1f scene=%dx%d dest=%dx%d%s",
                layerId, n, avg, p95, sorted[n - 1], 1000f / avg, WIDTH, HEIGHT, destWidth, destHeight,
                config.glitch == null ? ""
                        : String.format(Locale.US, " glitch=%s bursts=%d peak=%.2f",
                        glitch != null ? "on" : "direct", burstCount, peakBurst)));
        host.stats(avg, p95, n, videoTex != null);
        peakBurst = 0f;
        frameIndex = 0;
        windowStart = now;
    }

    void release() {
        if (videoTex != null) {
            videoTex.release();
            videoTex = null;
        }
        if (atmosGlass != null) {
            atmosGlass.release();
            atmosGlass = null;
        }
        if (glitch != null) {
            glitch.release();
            glitch = null;
        }
        if (program != null) {
            program.delete();
            program = null;
        }
        started = false;
    }

    private void fail() {
        if (failedOnce) return;
        failedOnce = true;
        started = false;
        failed.run();
    }
}
