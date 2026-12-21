package com.gathin.tvhome.design.performance;

import android.content.Context;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewTreeObserver;
import android.widget.FrameLayout;
import android.widget.TextView;

import java.util.Locale;

/**
 * Small, noninteractive rendered-frame HUD. It attaches only when the TV option is on, measures
 * the app's actual draw callbacks (not the display refresh), keeps a bounded window, and updates
 * text twice a second. Off removes the view, listener and callback.
 */
public final class PerformanceHud {
    private static final int CAPACITY = 180;
    private static final long UPDATE_MS = 500;
    /** Draw-to-draw interval budget; this is not Android's FrameMetrics deadline-jank count. */
    private static final long JANK_NS = 16_700_000L;

    private final ViewGroup root;
    private final TextView label;
    private final FrameWindow window = new FrameWindow(CAPACITY);
    private final Handler handler = new Handler(Looper.getMainLooper());
    private ViewTreeObserver.OnDrawListener listener;
    private long lastDraw;
    private boolean attached;

    private final Runnable publish = new Runnable() {
        @Override public void run() {
            if (!attached) return;
            FrameWindow.Stats stats = window.stats(JANK_NS);
            int samples = window.count();
            if (samples == 0) {
                label.setText("RENDERED · waiting for a draw");
            } else {
                double fps = stats.mean <= 0 ? 0 : 1_000_000_000d / stats.mean;
                label.setText(String.format(Locale.US,
                        "RENDERED %.1f/s · Δ50 %.1fms · Δ95 %.1fms · Δ99 %.1fms · Δ>16.7 %d/%d",
                        fps, stats.p50 / 1e6, stats.p95 / 1e6, stats.p99 / 1e6,
                        stats.jank, samples));
            }
            handler.postDelayed(this, UPDATE_MS);
        }
    };

    private PerformanceHud(ViewGroup root) {
        this.root = root;
        label = new TextView(root.getContext());
        label.setTextColor(Color.WHITE);
        label.setTextSize(11);
        label.setSingleLine(true);
        label.setGravity(Gravity.CENTER_VERTICAL);
        label.setPadding(dp(8), dp(3), dp(8), dp(3));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(0xCC080A0E);
        bg.setCornerRadius(dp(6));
        bg.setStroke(Math.max(1, dp(1)), 0x6648E0C0);
        label.setBackground(bg);
        label.setText("RENDERED · waiting for a draw");
        label.setFocusable(false);
        label.setClickable(false);
        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.TOP | Gravity.END);
        lp.topMargin = dp(12);
        lp.rightMargin = dp(12);
        root.addView(label, lp);
    }

    public static PerformanceHud attach(Context context, ViewGroup root, boolean enabled) {
        if (!enabled || root == null) return null;
        PerformanceHud hud = new PerformanceHud(root);
        hud.listener = () -> {
            long now = SystemClock.elapsedRealtimeNanos();
            if (hud.lastDraw > 0) hud.window.add(now - hud.lastDraw);
            hud.lastDraw = now;
        };
        root.getViewTreeObserver().addOnDrawListener(hud.listener);
        hud.attached = true;
        hud.handler.post(hud.publish);
        return hud;
    }

    public void detach() {
        if (!attached) return;
        attached = false;
        handler.removeCallbacksAndMessages(null);
        if (listener != null) {
            ViewTreeObserver observer = root.getViewTreeObserver();
            if (observer.isAlive()) observer.removeOnDrawListener(listener);
            listener = null;
        }
        if (label.getParent() == root) root.removeView(label);
    }

    private int dp(int value) {
        return Math.max(1, Math.round(value * root.getResources().getDisplayMetrics().density));
    }
}
