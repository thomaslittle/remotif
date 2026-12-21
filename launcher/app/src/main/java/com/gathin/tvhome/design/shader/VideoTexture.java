package com.gathin.tvhome.design.shader;

import android.content.res.AssetFileDescriptor;
import android.content.res.AssetManager;
import android.graphics.SurfaceTexture;
import android.media.MediaPlayer;
import android.opengl.GLES11Ext;
import android.opengl.GLES20;
import android.util.Log;
import android.view.Surface;

import java.util.concurrent.atomic.AtomicBoolean;

/**
 * A looping, muted video asset decoded on the hardware decoder into an external OES texture on
 * the shader's GL thread (the atmos droplet height map and city plates). Create, update and
 * release it on that thread. Playback is explicit, so a layer that is not visible costs nothing.
 */
final class VideoTexture {
    private static final String TAG = "AtmosVideo";

    private final String asset;
    private int texture;
    private SurfaceTexture surface;
    private Surface output;
    private MediaPlayer player;
    private final AtomicBoolean frameAvailable = new AtomicBoolean();
    private boolean playing;
    private boolean valid;
    final float[] transform = new float[16];
    int width, height;

    private VideoTexture(String asset) {
        this.asset = asset;
        android.opengl.Matrix.setIdentityM(transform, 0);
    }

    /** Null when the asset is missing or the decoder cannot start; the caller renders without it. */
    static VideoTexture open(AssetManager assets, String asset) {
        return open(asset, mp -> {
            try (AssetFileDescriptor fd = assets.openFd(asset)) {
                mp.setDataSource(fd.getFileDescriptor(), fd.getStartOffset(), fd.getLength());
            }
        });
    }

    /** A staged media file (the design's {@code shader.video}); null when it cannot be decoded. */
    static VideoTexture openFile(java.io.File file) {
        return open(file.getName(), mp -> mp.setDataSource(file.getAbsolutePath()));
    }

    private interface Source {
        void apply(MediaPlayer player) throws java.io.IOException;
    }

    private static VideoTexture open(String asset, Source source) {
        VideoTexture v = new VideoTexture(asset);
        try {
            int[] ids = new int[1];
            GLES20.glGenTextures(1, ids, 0);
            v.texture = ids[0];
            GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, v.texture);
            GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_LINEAR);
            GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_MAG_FILTER, GLES20.GL_LINEAR);
            GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_CLAMP_TO_EDGE);
            GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_WRAP_T, GLES20.GL_CLAMP_TO_EDGE);
            GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, 0);
            v.surface = new SurfaceTexture(v.texture);
            // The GL thread's looper is busy rendering, so callbacks are delivered on the main looper.
            v.surface.setOnFrameAvailableListener(st -> v.frameAvailable.set(true),
                    new android.os.Handler(android.os.Looper.getMainLooper()));
            v.output = new Surface(v.surface);
            MediaPlayer mp = new MediaPlayer();
            source.apply(mp);
            mp.setSurface(v.output);
            mp.setLooping(true);
            mp.setVolume(0f, 0f);
            mp.setOnErrorListener((p, what, extra) -> {
                Log.w(TAG, asset + " error " + what + "/" + extra + "; continuing without it");
                v.valid = false;
                return true;
            });
            // Synchronous: a one-off ~100 ms before the first frame. Asynchronous callbacks would be
            // posted to this thread's looper, which never runs while the render loop owns it.
            mp.prepare();
            v.width = mp.getVideoWidth();
            v.height = mp.getVideoHeight();
            v.player = mp;
            return v;
        } catch (Exception err) {
            Log.w(TAG, asset + " unavailable; continuing without it", err);
            v.release();
            return null;
        }
    }

    void play(boolean on) {
        if (player == null || on == playing) return;
        try {
            if (on) player.start();
            else player.pause();
            playing = on;
        } catch (IllegalStateException err) {
            playing = false;
        }
    }

    /** Latches the newest decoded frame; true when a frame is available to sample. */
    boolean update() {
        if (surface == null) return false;
        if (frameAvailable.getAndSet(false)) {
            try {
                surface.updateTexImage();
                surface.getTransformMatrix(transform);
                valid = true;
            } catch (RuntimeException err) {
                valid = false;
            }
        }
        return valid;
    }

    int texture() {
        return texture;
    }

    void release() {
        if (player != null) {
            try {
                player.release();
            } catch (RuntimeException ignored) {
            }
            player = null;
        }
        playing = false;
        if (output != null) {
            output.release();
            output = null;
        }
        if (surface != null) {
            surface.release();
            surface = null;
        }
        if (texture != 0) {
            GLES20.glDeleteTextures(1, new int[]{texture}, 0);
            texture = 0;
        }
        valid = false;
    }

    @Override
    public String toString() {
        return asset;
    }
}
