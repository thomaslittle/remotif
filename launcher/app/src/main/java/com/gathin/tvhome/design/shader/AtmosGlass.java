package com.gathin.tvhome.design.shader;

import android.content.res.AssetManager;
import android.opengl.GLES11Ext;
import android.opengl.GLES20;
import android.util.Log;

/**
 * The {@code atmos} pipeline after the soft sky:
 * <ol>
 *   <li>the sky (gradient, clouds, fog, flash glow) renders into a 640x360 texture;</li>
 *   <li>the detail pass ({@code atmos_glass.frag}) draws rain, snow, hail, seasonal motes, the bolt
 *       and frost into a 960x540 texture: soft or motion-blurred content, so its 2x upscale is
 *       invisible;</li>
 *   <li>the final pass ({@code atmos_final.frag}) writes the window at its real 1080p size: it
 *       draws the optional photographic city ({@link PhotoPlate}, sharp at full resolution, graded
 *       by the weather), refracts it and the detail through the droplet height-map video (an
 *       offline rain-on-glass simulation, {@code tools/atmos-droplets}) and draws the moon and
 *       stars crisp. With a city, the sky pass draws nothing and the detail adds over the photo.</li>
 * </ol>
 * The droplet video decodes on the hardware decoder and plays only while it is wet. If a
 * framebuffer or program cannot be built, {@link #prepare} returns false and the renderer draws the
 * soft sky directly; if a video fails, its layer is simply left out.
 */
final class AtmosGlass {
    private static final String TAG = "AtmosGL";
    static final int DETAIL_WIDTH = 960;
    static final int DETAIL_HEIGHT = 540;

    private final int width;
    private final int height;
    /** Day and night stills (assets paths; masks sit beside them), or null for an open sky. */
    private final String[] plateAssets;
    private GlUtil.Program detail;
    private GlUtil.Program finalPass;
    private GlUtil.Program platePass;
    private int plateFramebuffer, plateTexture;
    static final int PLATE_WIDTH = 1920;
    static final int PLATE_HEIGHT = 1080;
    private int vbo;
    private int skyFramebuffer, skyTexture;
    private int detailFramebuffer, detailTexture;
    private VideoTexture drops;
    private PhotoPlate plate;
    private boolean dropsValid;

    AtmosGlass(int width, int height, String[] plateAssets) {
        this.width = width;
        this.height = height;
        this.plateAssets = plateAssets;
    }

    boolean prepare(AssetManager assets, boolean es3, int vertexBuffer) {
        try {
            detail = GlUtil.Program.build(assets, "atmos_glass", es3,
                    "blob.vert", "atmos_glass.frag", new String[]{"aPos"});
            finalPass = GlUtil.Program.build(assets, "atmos_final", es3,
                    "blob.vert", "atmos_final.frag", new String[]{"aPos"}, true);
            vbo = vertexBuffer;
            int[] sky = target(width, height);
            int[] det = target(DETAIL_WIDTH, DETAIL_HEIGHT);
            if (sky == null || det == null) {
                release();
                return false;
            }
            skyTexture = sky[0];
            skyFramebuffer = sky[1];
            detailTexture = det[0];
            detailFramebuffer = det[1];
            drops = VideoTexture.open(assets, "atmos/droplets.mp4");
            if (plateAssets != null) plate = PhotoPlate.load(assets, plateAssets[0], plateAssets[1]);
            if (plate != null) {
                int[] cache = target(PLATE_WIDTH, PLATE_HEIGHT);
                if (cache == null) {
                    plate.release();
                    plate = null;
                } else {
                    plateTexture = cache[0];
                    plateFramebuffer = cache[1];
                    platePass = GlUtil.Program.build(assets, "atmos_plate", es3,
                            "blob.vert", "atmos_plate.frag", new String[]{"aPos"});
                }
            }
            Log.i(TAG, "atmos ready · sky " + width + "x" + height + " · detail " + DETAIL_WIDTH
                    + "x" + DETAIL_HEIGHT + " · droplets " + (drops != null ? "video" : "off")
                    + " · city " + (plate != null ? String.join(" / ", plateAssets) : "none"));
            return true;
        } catch (RuntimeException | OutOfMemoryError err) {
            Log.e(TAG, "atmos glass unavailable; drawing the soft sky directly", err);
            release();
            return false;
        }
    }

    /** A colour texture and its framebuffer, or null when the framebuffer is incomplete. */
    private static int[] target(int w, int h) {
        int[] ids = new int[1];
        GLES20.glGenTextures(1, ids, 0);
        int texture = ids[0];
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, texture);
        GLES20.glTexImage2D(GLES20.GL_TEXTURE_2D, 0, GLES20.GL_RGBA, w, h, 0,
                GLES20.GL_RGBA, GLES20.GL_UNSIGNED_BYTE, null);
        GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_LINEAR);
        GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_MAG_FILTER, GLES20.GL_LINEAR);
        GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_CLAMP_TO_EDGE);
        GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_WRAP_T, GLES20.GL_CLAMP_TO_EDGE);
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, 0);
        GLES20.glGenFramebuffers(1, ids, 0);
        int framebuffer = ids[0];
        GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, framebuffer);
        GLES20.glFramebufferTexture2D(GLES20.GL_FRAMEBUFFER, GLES20.GL_COLOR_ATTACHMENT0,
                GLES20.GL_TEXTURE_2D, texture, 0);
        int status = GLES20.glCheckFramebufferStatus(GLES20.GL_FRAMEBUFFER);
        GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, 0);
        if (status != GLES20.GL_FRAMEBUFFER_COMPLETE) {
            Log.w(TAG, "atmos framebuffer incomplete: 0x" + Integer.toHexString(status));
            GLES20.glDeleteFramebuffers(1, new int[]{framebuffer}, 0);
            GLES20.glDeleteTextures(1, new int[]{texture}, 0);
            return null;
        }
        return new int[]{texture, framebuffer};
    }

    /** Plays the droplet video only while the glass is wet, then latches its new frame. */
    void updateVideo(boolean wet) {
        if (drops != null) {
            drops.play(wet);
            dropsValid = wet && drops.update();
        }
    }

    /**
     * Redirects the sky draw into its texture. {@code half} 0 or 1 limits the draw to the bottom or
     * top half (so a full refresh costs the same every frame); -1 draws all of it.
     */
    void beginScene(int half) {
        GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, skyFramebuffer);
        GLES20.glDisable(GLES20.GL_BLEND);
        GLES20.glViewport(0, 0, width, height);
        if (half < 0) {
            GLES20.glDisable(GLES20.GL_SCISSOR_TEST);
        } else {
            GLES20.glEnable(GLES20.GL_SCISSOR_TEST);
            GLES20.glScissor(0, half * height / 2, width, height / 2);
        }
        GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT);
    }

    /** True when a photographic city is loaded; the sky pass then draws nothing. */
    boolean hasPlate() {
        return plate != null;
    }

    /** False for a night-only city ({@code neon}): it never switches to a day still. */
    boolean hasDayStill() {
        return plate != null && plate.day != plate.night;
    }

    /**
     * Binds the city cache and the city program with its stills; set the weather uniforms, then
     * {@link #draw}. Called only when the grade's inputs change.
     */
    GlUtil.Program bindPlate() {
        GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, plateFramebuffer);
        GLES20.glDisable(GLES20.GL_SCISSOR_TEST);
        GLES20.glDisable(GLES20.GL_BLEND);
        GLES20.glViewport(0, 0, PLATE_WIDTH, PLATE_HEIGHT);
        platePass.use();
        bind(GLES20.GL_TEXTURE0, plate.day);
        platePass.set1i("uPlateDay", 0);
        bind(GLES20.GL_TEXTURE1, plate.night);
        platePass.set1i("uPlateNight", 1);
        bind(GLES20.GL_TEXTURE2, plate.dayMask);
        platePass.set1i("uPlateDayMask", 2);
        bind(GLES20.GL_TEXTURE3, plate.nightMask);
        platePass.set1i("uPlateNightMask", 3);
        GLES20.glActiveTexture(GLES20.GL_TEXTURE0);
        return platePass;
    }

    void endScene() {
        GLES20.glDisable(GLES20.GL_SCISSOR_TEST);
    }

    /** Binds the detail target and program, sampling the sky and plate; set uniforms, then {@link #draw}. */
    GlUtil.Program bindDetail() {
        GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, detailFramebuffer);
        GLES20.glDisable(GLES20.GL_SCISSOR_TEST);
        GLES20.glDisable(GLES20.GL_BLEND);
        GLES20.glViewport(0, 0, DETAIL_WIDTH, DETAIL_HEIGHT);
        detail.use();
        GLES20.glActiveTexture(GLES20.GL_TEXTURE0);
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, skyTexture);
        detail.set1i("uScene", 0);
        detail.set2f("uTexel", 1f / width, 1f / height);
        return detail;
    }

    /** Binds the window and the final program, sampling the detail and the droplets. */
    GlUtil.Program bindFinal(int destWidth, int destHeight) {
        GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, 0);
        GLES20.glDisable(GLES20.GL_SCISSOR_TEST);
        GLES20.glDisable(GLES20.GL_BLEND);
        int[] viewport = ShaderViewport.fullBleed(destWidth, destHeight);
        GLES20.glViewport(viewport[0], viewport[1], viewport[2], viewport[3]);
        finalPass.use();
        GLES20.glActiveTexture(GLES20.GL_TEXTURE0);
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, detailTexture);
        finalPass.set1i("uDetail", 0);
        GLES20.glActiveTexture(GLES20.GL_TEXTURE1);
        GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, drops != null ? drops.texture() : 0);
        finalPass.set1i("uDrops", 1);
        if (drops != null) finalPass.setMatrix4("uDropXf", drops.transform);
        finalPass.set2f("uDropTexel", 1f / 1920f, 1f / 1080f);
        finalPass.set1f("uDropsOn", dropsValid ? 1f : 0f);
        finalPass.set1f("uPlateOn", plate != null ? 1f : 0f);
        if (plate != null) {
            bind(GLES20.GL_TEXTURE2, plateTexture);
            finalPass.set1i("uPlateCache", 2);
            bind(GLES20.GL_TEXTURE3, plate.nightMask);
            finalPass.set1i("uPlateNightMask", 3);
        }
        GLES20.glActiveTexture(GLES20.GL_TEXTURE0);
        return finalPass;
    }

    private static void bind(int unit, int texture) {
        GLES20.glActiveTexture(unit);
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, texture);
    }

    void draw() {
        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, vbo);
        GLES20.glEnableVertexAttribArray(0);
        GLES20.glVertexAttribPointer(0, 2, GLES20.GL_FLOAT, false, 8, 0);
        GLES20.glDrawArrays(GLES20.GL_TRIANGLES, 0, 3);
        GLES20.glDisableVertexAttribArray(0);
        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, 0);
    }

    void release() {
        if (drops != null) {
            drops.release();
            drops = null;
        }
        if (plate != null) {
            plate.release();
            plate = null;
        }
        for (int fb : new int[]{skyFramebuffer, detailFramebuffer, plateFramebuffer}) {
            if (fb != 0) GLES20.glDeleteFramebuffers(1, new int[]{fb}, 0);
        }
        for (int tex : new int[]{skyTexture, detailTexture, plateTexture}) {
            if (tex != 0) GLES20.glDeleteTextures(1, new int[]{tex}, 0);
        }
        skyFramebuffer = detailFramebuffer = plateFramebuffer = 0;
        skyTexture = detailTexture = plateTexture = 0;
        if (platePass != null) {
            platePass.delete();
            platePass = null;
        }
        if (detail != null) {
            detail.delete();
            detail = null;
        }
        if (finalPass != null) {
            finalPass.delete();
            finalPass = null;
        }
        vbo = 0;
    }
}
