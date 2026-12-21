package com.gathin.tvhome.design.shader;

import android.content.res.AssetManager;
import android.opengl.GLES20;
import android.util.Log;

/**
 * The ported shaders.com "Glitch" filter as a second GLES pass. The scene renderer draws the
 * animated blob into an offscreen colour texture, then this pass samples that texture through
 * the glitch geometry (band displacement, block shift, mirror flips, RGB split, neon fills and
 * distortion-gated scanlines) and writes the finished backdrop to the window surface.
 *
 * <p>It sits behind the native widget views, so no text or icon is ever displaced: the design's
 * panels stay crisp over the tearing background. If the framebuffer or program cannot be
 * created, {@link #prepare} returns false and the renderer draws the blob directly, which is
 * the same gradient/scene fallback the design declares for non-launcher renderers.
 */
final class GlitchPass {
    private static final String TAG = "GlitchGL";

    private final ShaderConfig.Glitch config;
    private final int width;
    private final int height;

    private GlUtil.Program program;
    private int vbo;
    private int framebuffer;
    private int texture;
    private boolean ready;

    GlitchPass(ShaderConfig.Glitch config, int width, int height) {
        this.config = config;
        this.width = width;
        this.height = height;
    }

    boolean isReady() {
        return ready;
    }

    /** Builds the program and the offscreen target. False keeps the caller on the direct path. */
    boolean prepare(AssetManager assets, boolean es3, int vertexBuffer) {
        try {
            program = GlUtil.Program.build(assets, "glitch", es3,
                    "blob.vert", "glitch.frag", new String[]{"aPos"});
            vbo = vertexBuffer;
            int[] ids = new int[1];
            GLES20.glGenTextures(1, ids, 0);
            texture = ids[0];
            GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, texture);
            GLES20.glTexImage2D(GLES20.GL_TEXTURE_2D, 0, GLES20.GL_RGBA, width, height, 0,
                    GLES20.GL_RGBA, GLES20.GL_UNSIGNED_BYTE, null);
            GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_MIN_FILTER,
                    GLES20.GL_LINEAR);
            GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_MAG_FILTER,
                    GLES20.GL_LINEAR);
            GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_WRAP_S,
                    GLES20.GL_CLAMP_TO_EDGE);
            GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_WRAP_T,
                    GLES20.GL_CLAMP_TO_EDGE);
            GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, 0);

            GLES20.glGenFramebuffers(1, ids, 0);
            framebuffer = ids[0];
            GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, framebuffer);
            GLES20.glFramebufferTexture2D(GLES20.GL_FRAMEBUFFER, GLES20.GL_COLOR_ATTACHMENT0,
                    GLES20.GL_TEXTURE_2D, texture, 0);
            int status = GLES20.glCheckFramebufferStatus(GLES20.GL_FRAMEBUFFER);
            GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, 0);
            if (status != GLES20.GL_FRAMEBUFFER_COMPLETE) {
                Log.w(TAG, "glitch framebuffer incomplete: 0x" + Integer.toHexString(status));
                release();
                return false;
            }
            ready = true;
            Log.i(TAG, "glitch ready · " + width + "x" + height + " · intensity "
                    + config.intensity + " · every " + config.intervalMs + "ms for "
                    + config.burstMs + "ms");
            return true;
        } catch (RuntimeException | OutOfMemoryError err) {
            Log.e(TAG, "glitch pass unavailable; drawing the scene directly", err);
            release();
            return false;
        }
    }

    /** Redirects the scene draw into the offscreen texture. */
    void beginScene() {
        GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, framebuffer);
        // The scene target is ours: own the viewport and the per-pass state, don't inherit the
        // previous pass's window viewport.
        GLES20.glDisable(GLES20.GL_SCISSOR_TEST);
        GLES20.glDisable(GLES20.GL_BLEND);
        GLES20.glViewport(0, 0, width, height);
        GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT);
    }

    /**
     * Composites the offscreen scene through the glitch filter onto the window surface. The
     * destination is the real EGL surface size, which is not always the scene's 640x360, so the
     * viewport covers all of it and the scene is upscaled by the sample.
     */
    void composite(float time, float burst, float seed, int destWidth, int destHeight) {
        GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, 0);
        GLES20.glDisable(GLES20.GL_SCISSOR_TEST);
        GLES20.glDisable(GLES20.GL_BLEND);
        int[] viewport = ShaderViewport.fullBleed(destWidth, destHeight);
        GLES20.glViewport(viewport[0], viewport[1], viewport[2], viewport[3]);

        program.use();
        GLES20.glActiveTexture(GLES20.GL_TEXTURE0);
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, texture);
        program.set1i("uScene", 0);
        program.set1f("uBurst", burst);
        program.set1f("uSeed", seed);
        program.set1f("uIntensity", config.intensity);
        program.set1f("uTime", time);
        program.set1f("uRgbShift", config.rgbShift);
        program.set1f("uBlockDensity", config.blockDensity);
        program.set1f("uMirror", config.mirror);
        program.set1f("uColorBars", config.colorBars);
        program.set1f("uScanlines", config.scanlines);
        program.set1f("uRows", height);

        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, vbo);
        GLES20.glEnableVertexAttribArray(0);
        GLES20.glVertexAttribPointer(0, 2, GLES20.GL_FLOAT, false, 8, 0);
        GLES20.glDrawArrays(GLES20.GL_TRIANGLES, 0, 3);
        GLES20.glDisableVertexAttribArray(0);
        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, 0);
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, 0);
    }

    void release() {
        ready = false;
        if (framebuffer != 0) {
            GLES20.glDeleteFramebuffers(1, new int[]{framebuffer}, 0);
            framebuffer = 0;
        }
        if (texture != 0) {
            GLES20.glDeleteTextures(1, new int[]{texture}, 0);
            texture = 0;
        }
        if (program != null) {
            program.delete();
            program = null;
        }
        vbo = 0;
    }
}
