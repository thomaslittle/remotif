package com.gathin.tvhome.design.widgets;

import android.graphics.Bitmap;
import android.graphics.BitmapShader;
import android.graphics.Canvas;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Shader;
import android.graphics.drawable.Drawable;

import com.gathin.tvhome.R;
import com.gathin.tvhome.core.doc.Source;
import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.Style;

import java.util.List;

/**
 * {@code image}: a framed picture from a {@code sources[]} id, an http(s) URL or
 * {@code brand:mark} (the approved Remotif mark bundled as a vector, rasterized at the widget's
 * real pixel size), fitted
 * {@code cover}/{@code contain}/{@code tile}, optionally in a newspaper duotone or grayscale and
 * under a scrim. Tones are applied once per image off the main thread; changes crossfade.
 * Rounded clipping belongs to the host panel.
 */
final class ImageWidget extends DataWidget {

    private static final long URL_REFRESH_MS = 6 * 3_600_000L;
    /** Bundled brand artwork; no network and no image cache. */
    static final String BRAND_MARK = "brand:mark";

    private final String src;
    private final String fit;
    private final float scrim;
    private final Duotone tone;
    private final Crossfade fade;
    private boolean subscribed;
    private int serial;

    private Bitmap image, previousImage;
    private final Paint bitmapPaint = new Paint(Paint.FILTER_BITMAP_FLAG | Paint.ANTI_ALIAS_FLAG);
    private final Paint scrimPaint;
    private final Paint placeholder;

    ImageWidget(WidgetNode node, Style style, DesignContext ctx) {
        super(node, style, ctx);
        src = style.prop("src", "").trim();
        fit = style.prop("fit", "cover");
        scrim = (float) Math.max(0, Math.min(1, style.prop("scrim", 0.0)));
        List<Integer> duo = style.propColors("duotone");
        if (duo.size() >= 2) tone = new Duotone(duo.get(0), duo.get(1), 0.45);
        else if (style.prop("grayscale", false)) tone = Duotone.grayscale();
        else tone = null;
        fade = new Crossfade(view, 1100);
        scrimPaint = DataInk.fill(DataInk.alpha(0xFF000000, scrim));
        placeholder = DataInk.fill(DataInk.alpha(style.muted, 0.08f));
    }

    private boolean isSource() {
        for (Source s : ctx.document().sources()) if (src.equals(s.id())) return true;
        return false;
    }

    @Override
    void onStart() {
        if (src.isEmpty()) {
            noData();
            return;
        }
        if (isSource()) {
            if (subscribed) return;
            subscribed = true;
            ctx.observeSource(src, (bitmap, title, credit) -> {
                if (bitmap != null) process(bitmap);
            });
        } else if (Artwork.LUNAR_NEARSIDE.equals(src)) {
            Bitmap bitmap = Artwork.builtin(ctx.android(), src);
            if (bitmap != null) process(bitmap); else noData();
        } else if (BRAND_MARK.equals(src)) {
            Drawable mark = ctx.android().getDrawable(R.drawable.brand_mark);
            int side = Math.max(64, Math.min(1024, targetWidth()));
            if (node.rect() != null) side = Math.max(64, Math.min(side,
                    Math.round(ctx.px(Math.min(node.rect().w(), node.rect().h())))));
            Bitmap bitmap = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888);
            mark.setBounds(0, 0, side, side);
            mark.draw(new Canvas(bitmap));
            process(bitmap);
        } else if (src.startsWith("https://") || src.startsWith("http://")) {
            every(URL_REFRESH_MS, () -> {
                int maxW = targetWidth();
                String key = "img-" + Integer.toHexString(src.hashCode());
                work(() -> {
                    Bitmap b = ctx.fetchBitmap(src, maxW, key);
                    return b == null ? null : toned(b, maxW);
                }, this::show);
            });
        } else {
            noData();
        }
    }

    @Override
    void onStop() {
        fade.end();
        previousImage = null;
    }

    private int targetWidth() {
        int w = view.getWidth();
        if (w <= 0 && node.rect() != null) w = Math.round(ctx.px(node.rect().w()));
        return Math.max(64, Math.min(1920, w <= 0 ? 1280 : w));
    }

    /** Source bitmaps arrive on main; tone them on io. */
    private void process(Bitmap bitmap) {
        int maxW = targetWidth();
        int mine = ++serial;
        if (tone == null) {
            show(bitmap);
            return;
        }
        ctx.io().execute(() -> {
            Bitmap out;
            try {
                out = toned(bitmap, maxW);
            } catch (RuntimeException | OutOfMemoryError e) {
                out = null;
            }
            final Bitmap result = out;
            ctx.main().post(() -> {
                if (result != null && mine == serial) show(result);
            });
        });
    }

    /** A software copy scaled to at most the view width (×1.25 for cover crops), then toned. */
    private Bitmap toned(Bitmap in, int maxW) {
        int limit = Math.round(maxW * 1.25f);
        Bitmap b = in;
        if (b.getWidth() > limit) {
            int h = Math.max(1, Math.round(b.getHeight() * (limit / (float) b.getWidth())));
            if (b.getConfig() == Bitmap.Config.HARDWARE) b = b.copy(Bitmap.Config.ARGB_8888, false);
            b = Bitmap.createScaledBitmap(b, limit, h, true);
        }
        if (tone == null) {
            return b.getConfig() == Bitmap.Config.HARDWARE ? b.copy(Bitmap.Config.ARGB_8888, false) : b;
        }
        Bitmap out = b == in || !b.isMutable() || b.getConfig() != Bitmap.Config.ARGB_8888
                ? b.copy(Bitmap.Config.ARGB_8888, true) : b;
        int w = out.getWidth(), h = out.getHeight();
        int[] px = new int[w * h];
        out.getPixels(px, 0, w, 0, 0, w, h);
        tone.apply(px);
        out.setPixels(px, 0, w, 0, 0, w, h);
        return out;
    }

    private void show(Bitmap b) {
        if (b == image) return;
        previousImage = hasData ? image : null;
        image = b;
        dataReady();
        if (previousImage != null) fade.start();
    }

    @Override
    void drawPlaceholder(Canvas c, float w, float h) {
        c.drawRect(0, 0, w, h, placeholder);
    }

    @Override
    void draw(Canvas c, float w, float h) {
        if (image == null) return;
        Bitmap prev = previousImage;
        fade.draw(c, w, h, 0, prev == null ? null : cv -> paint(cv, prev, w, h), cv -> paint(cv, image, w, h));
        if (!fade.running()) previousImage = null;
        if (scrim > 0) c.drawRect(0, 0, w, h, scrimPaint);
    }

    private void paint(Canvas c, Bitmap b, float w, float h) {
        if (b.isRecycled()) return;
        if ("tile".equals(fit)) {
            Paint p = new Paint(bitmapPaint);
            p.setShader(new BitmapShader(b, Shader.TileMode.REPEAT, Shader.TileMode.REPEAT));
            c.drawRect(0, 0, w, h, p);
            return;
        }
        float bw = b.getWidth(), bh = b.getHeight();
        float s = "contain".equals(fit) ? Math.min(w / bw, h / bh) : Math.max(w / bw, h / bh);
        Matrix m = new Matrix();
        m.setScale(s, s);
        m.postTranslate((w - bw * s) / 2f, (h - bh * s) / 2f);
        c.save();
        c.clipRect(0, 0, w, h);
        c.drawBitmap(b, m, bitmapPaint);
        c.restore();
    }
}
