package com.gathin.tvhome.design.widgets;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import com.gathin.tvhome.R;
import java.lang.ref.WeakReference;

/** Small, bounded built-in artwork registry. No caller-chosen files or network access. */
final class Artwork {
    static final String LUNAR_NEARSIDE = "artwork:lunar-nearside";
    private static WeakReference<Bitmap> lunar = new WeakReference<>(null);
    static synchronized Bitmap builtin(Context context, String id) {
        if (!LUNAR_NEARSIDE.equals(id)) return null;
        Bitmap bitmap = lunar.get();
        if (bitmap == null || bitmap.isRecycled()) {
            bitmap = BitmapFactory.decodeResource(context.getResources(), R.drawable.lunar_nearside);
            lunar = new WeakReference<>(bitmap);
        }
        return bitmap;
    }
    private Artwork() {}
}
