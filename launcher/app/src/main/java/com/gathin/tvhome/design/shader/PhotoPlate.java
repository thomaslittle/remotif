package com.gathin.tvhome.design.shader;

import android.content.res.AssetManager;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.opengl.GLES20;
import android.opengl.GLUtils;
import android.util.Log;

import java.io.IOException;
import java.io.InputStream;

/**
 * The photographic city behind the {@code atmos} sky: a day and a night still, each with a sky mask
 * (white where open sky shows). The day mask lets the live sky replace the photo's own (blue when it
 * is clear outside); the night mask keeps the moon off the towers. Each still is
 * 2112x1188 (10 % larger than the window, so focus parallax never shows an edge), reprojected from a
 * CC0 panorama by {@code tools/atmos-plates/panorama_plate.py}. They are plain textures
 * sampled in the 1080p final pass: no video decoder, no upscale.
 */
final class PhotoPlate {
    private static final String TAG = "PhotoPlate";

    final int day;
    final int night;
    final int dayMask;
    final int nightMask;

    private PhotoPlate(int day, int night, int dayMask, int nightMask) {
        this.day = day;
        this.night = night;
        this.dayMask = dayMask;
        this.nightMask = nightMask;
    }

    /** {@code dayAsset} may equal {@code nightAsset} for a night-only city. Null when a still cannot load. */
    static PhotoPlate load(AssetManager assets, String dayAsset, String nightAsset) {
        int night = texture(assets, nightAsset);
        if (night == 0) return null;
        int nightMask = texture(assets, maskOf(nightAsset));
        if (dayAsset.equals(nightAsset)) return new PhotoPlate(night, night, nightMask, nightMask);
        int day = texture(assets, dayAsset);
        if (day == 0) return new PhotoPlate(night, night, nightMask, nightMask);
        return new PhotoPlate(day, night, texture(assets, maskOf(dayAsset)), nightMask);
    }

    /** {@code atmos/city-day.jpg} → {@code atmos/city-day-sky.png}. */
    static String maskOf(String still) {
        return still.substring(0, still.lastIndexOf('.')) + "-sky.png";
    }

    private static int texture(AssetManager assets, String path) {
        Bitmap bitmap;
        try (InputStream in = assets.open(path)) {
            BitmapFactory.Options options = new BitmapFactory.Options();
            options.inPreferredConfig = Bitmap.Config.ARGB_8888;
            options.inScaled = false;
            bitmap = BitmapFactory.decodeStream(in, null, options);
        } catch (IOException e) {
            Log.w(TAG, "city plate " + path + " missing", e);
            return 0;
        }
        if (bitmap == null) {
            Log.w(TAG, "city plate " + path + " could not be decoded");
            return 0;
        }
        int[] ids = new int[1];
        GLES20.glGenTextures(1, ids, 0);
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, ids[0]);
        GLUtils.texImage2D(GLES20.GL_TEXTURE_2D, 0, bitmap, 0);
        // Shown at 0.91x: bilinear is sharp and alias-free here, and half the cost of trilinear.
        GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_LINEAR);
        GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_MAG_FILTER, GLES20.GL_LINEAR);
        GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_CLAMP_TO_EDGE);
        GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_WRAP_T, GLES20.GL_CLAMP_TO_EDGE);
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, 0);
        Log.i(TAG, "city plate " + path + " " + bitmap.getWidth() + "x" + bitmap.getHeight());
        bitmap.recycle();
        return ids[0];
    }

    void release() {
        for (int t : day != night ? new int[]{day, night, dayMask, nightMask} : new int[]{night, nightMask}) {
            if (t != 0) GLES20.glDeleteTextures(1, new int[]{t}, 0);
        }
    }
}
