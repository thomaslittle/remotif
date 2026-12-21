package com.gathin.tvhome.design.alerts;

import android.content.Context;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.DecelerateInterpolator;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

import com.gathin.tvhome.core.alerts.AlertEvent;
import com.gathin.tvhome.core.alerts.AlertPreferences;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.TvType;

/**
 * One compact banner over the current Remotif surface. It never takes focus, never leaves its
 * parent and never captures pixels; it reads the template's font and colour tokens when the host
 * has them, and releases every animation in {@link #clear()}.
 */
public final class AlertLayer implements AlertRuntime.Layer {
    /** Template tokens for the banner; falls back to the panel palette without a design. */
    public interface Style {
        DesignContext.Font font(String token);
        int color(String token, int fallback);
        float px(double units);
        float animatorScale();
    }

    private final Context context;
    private final ViewGroup parent;
    private final Style style;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Runnable exitTask = this::exit;
    private View card;
    private Runnable onFinished;
    private float exitTranslation;

    public AlertLayer(Context context, ViewGroup parent, Style style) {
        this.context = context;
        this.parent = parent;
        this.style = style;
    }

    public static Style panelStyle(Context context) {
        final float density = context.getResources().getDisplayMetrics().density;
        final Typeface regular = TvType.regular(context);
        final Typeface bold = TvType.bold(context);
        return new Style() {
            @Override public DesignContext.Font font(String token) {
                boolean title = "title".equals(token) || "headline".equals(token) || "brand".equals(token);
                return new DesignContext.Font(title ? bold : regular,
                        (title ? 27 : 20) * density, 0f, 1.15f, "none");
            }
            @Override public int color(String token, int fallback) {
                switch (token == null ? "" : token) {
                    case "text": return 0xFFF3EDE2;
                    case "muted": return 0xFF98A4B2;
                    case "accent": return 0xFF7FE8C8;
                    case "line": return 0x33F3EDE2;
                    case "panel": return 0xF2121B26;
                    default: return fallback;
                }
            }
            @Override public float px(double units) { return (float) (units * density); }
            @Override public float animatorScale() {
                try {
                    return Settings.Global.getFloat(context.getContentResolver(),
                            Settings.Global.ANIMATOR_DURATION_SCALE, 1f);
                } catch (RuntimeException unavailable) {
                    return 1f;
                }
            }
        };
    }

    public static Style designStyle(DesignContext context) {
        return new Style() {
            @Override public DesignContext.Font font(String token) { return context.font(token); }
            @Override public int color(String token, int fallback) { return context.color(token, fallback); }
            @Override public float px(double units) { return context.px(units); }
            @Override public float animatorScale() {
                try {
                    return Settings.Global.getFloat(context.android().getContentResolver(),
                            Settings.Global.ANIMATOR_DURATION_SCALE, 1f);
                } catch (RuntimeException unavailable) {
                    return 1f;
                }
            }
        };
    }

    /** Shows one event for the preferred duration, then reports completion exactly once. */
    public void show(AlertEvent event, AlertPreferences prefs, Runnable onFinished) {
        clear();
        this.onFinished = onFinished;
        int available = parent.getWidth() > 0
                ? parent.getWidth()
                : context.getResources().getDisplayMetrics().widthPixels;
        View banner = build(event);
        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                (int) Math.min(available * 0.44f, style.px(460)),
                ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.gravity = gravity(prefs.position);
        int margin = (int) style.px(48);
        lp.setMargins(margin, margin, margin, margin);
        banner.setAlpha(0f);
        banner.setTranslationY(entryTranslation(prefs.position));
        exitTranslation = exitTranslation(prefs.position);
        parent.addView(banner, lp);
        card = banner;
        if (style.animatorScale() <= 0f) {
            banner.setAlpha(1f);
            banner.setTranslationY(0f);
        } else {
            banner.animate().alpha(1f).translationY(0f).setDuration(220)
                    .setInterpolator(new DecelerateInterpolator()).start();
        }
        main.postDelayed(exitTask, Math.max(4, prefs.durationSeconds) * 1000L);
    }

    /** Removes the banner and every pending animation without calling the completion callback. */
    public void clear() {
        main.removeCallbacks(exitTask);
        onFinished = null;
        if (card != null) {
            card.animate().cancel();
            ViewGroup owner = (ViewGroup) card.getParent();
            if (owner != null) owner.removeView(card);
            card = null;
        }
    }

    private void exit() {
        View banner = card;
        if (banner == null) return;
        if (style.animatorScale() <= 0f) {
            Runnable done = onFinished;
            onFinished = null;
            main.removeCallbacks(exitTask);
            ViewGroup owner = (ViewGroup) banner.getParent();
            if (owner != null) owner.removeView(banner);
            card = null;
            if (done != null) done.run();
            return;
        }
        banner.animate().alpha(0f).translationY(exitTranslation).setDuration(160)
                .withEndAction(() -> {
                    if (card != banner) return;
                    card = null;
                    ViewGroup owner = (ViewGroup) banner.getParent();
                    if (owner != null) owner.removeView(banner);
                    finish();
                }).start();
    }

    private void finish() {
        Runnable done = onFinished;
        onFinished = null;
        if (done != null) done.run();
    }

    private View build(AlertEvent event) {
        LinearLayout box = new LinearLayout(context);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding((int) style.px(24), (int) style.px(18),
                (int) style.px(24), (int) style.px(20));
        GradientDrawable background = new GradientDrawable();
        background.setColor(style.color("panel", 0xF2121B26));
        background.setCornerRadius(style.px(18));
        background.setStroke(Math.max(1, (int) style.px(1)), style.color("line", 0x33F3EDE2));
        box.setBackground(background);
        box.setFocusable(false);
        box.setClickable(false);
        box.setFocusableInTouchMode(false);
        box.setDescendantFocusability(ViewGroup.FOCUS_BLOCK_DESCENDANTS);

        TextView title = new TextView(context);
        DesignContext.Font titleFont = style.font("title");
        title.setTypeface(titleFont.typeface);
        title.setTextSize(android.util.TypedValue.COMPLEX_UNIT_PX, titleFont.sizePx);
        title.setLetterSpacing(titleFont.tracking);
        title.setTextColor(style.color("text", Color.WHITE));
        title.setText(titleFont.apply(event.title));
        title.setMaxLines(2);
        title.setEllipsize(TextUtils.TruncateAt.END);
        box.addView(title);

        if (event.body != null && !event.body.isEmpty()) {
            TextView body = new TextView(context);
            DesignContext.Font bodyFont = style.font("body");
            body.setTypeface(bodyFont.typeface);
            body.setTextSize(android.util.TypedValue.COMPLEX_UNIT_PX, bodyFont.sizePx);
            body.setLetterSpacing(bodyFont.tracking);
            body.setTextColor(style.color("muted", 0xFF98A4B2));
            body.setText(bodyFont.apply(event.body));
            body.setMaxLines(2);
            body.setEllipsize(TextUtils.TruncateAt.END);
            body.setPadding(0, (int) style.px(6), 0, 0);
            box.addView(body);
        }
        return box;
    }

    private static int gravity(String position) {
        boolean bottom = "bottom_right".equals(position) || "bottom_left".equals(position);
        boolean end = "top_right".equals(position) || "bottom_right".equals(position);
        return (bottom ? Gravity.BOTTOM : Gravity.TOP) | (end ? Gravity.END : Gravity.START);
    }

    private float entryTranslation(String position) {
        return exitTranslation(position);
    }

    private float exitTranslation(String position) {
        boolean bottom = "bottom_right".equals(position) || "bottom_left".equals(position);
        return bottom ? style.px(16) : -style.px(16);
    }
}
