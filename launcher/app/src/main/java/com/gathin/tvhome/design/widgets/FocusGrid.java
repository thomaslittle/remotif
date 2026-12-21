package com.gathin.tvhome.design.widgets;

import android.content.Context;
import android.graphics.Rect;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/**
 * A container of focusable items laid out in rows of {@link #columns()}. D-pad moves between
 * items; at an edge the key is left unhandled (returns false) so the host routes focus to the
 * next widget. Remembers the last focused item.
 */
abstract class FocusGrid extends ViewGroup {
    /** Items in navigation order (only the ones laid out and shown). */
    protected final List<View> items = new ArrayList<>();
    private int last = -1;
    private final Rect tmp = new Rect();

    FocusGrid(Context context) {
        super(context);
        setClipChildren(false);
        setClipToPadding(false);
        setDescendantFocusability(FOCUS_AFTER_DESCENDANTS);
    }

    /** Items per navigation row. */
    protected abstract int columns();

    /** Hook to keep a focused item in view (scrolling containers). */
    protected void reveal(int index) {}

    /** Laid-out items, or every focusable child before the first layout. */
    List<View> focusables() {
        if (!items.isEmpty() || isLaidOut()) return Collections.unmodifiableList(new ArrayList<>(items));
        List<View> all = new ArrayList<>();
        for (int i = 0; i < getChildCount(); i++) {
            View v = getChildAt(i);
            if (v.isFocusable() && v.getVisibility() != GONE) all.add(v);
        }
        return all;
    }

    void onItemFocused(View item) {
        int i = items.indexOf(item);
        if (i < 0) return;
        last = i;
        reveal(i);
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        if (event.getAction() == KeyEvent.ACTION_DOWN) {
            int code = event.getKeyCode();
            if (code == KeyEvent.KEYCODE_DPAD_LEFT || code == KeyEvent.KEYCODE_DPAD_RIGHT
                    || code == KeyEvent.KEYCODE_DPAD_UP || code == KeyEvent.KEYCODE_DPAD_DOWN) {
                int i = items.indexOf(getFocusedChild());
                if (i >= 0) {
                    int t = target(i, code);
                    if (t < 0) return false;
                    items.get(t).requestFocus();
                    return true;
                }
            }
        }
        return super.dispatchKeyEvent(event);
    }

    private int target(int i, int code) {
        int n = items.size();
        int cols = Math.max(1, Math.min(columns(), n));
        int row = i / cols, col = i % cols, lastRow = (n - 1) / cols;
        boolean rtl = getLayoutDirection() == LAYOUT_DIRECTION_RTL;
        if (rtl && (code == KeyEvent.KEYCODE_DPAD_LEFT || code == KeyEvent.KEYCODE_DPAD_RIGHT)) {
            code = code == KeyEvent.KEYCODE_DPAD_LEFT ? KeyEvent.KEYCODE_DPAD_RIGHT : KeyEvent.KEYCODE_DPAD_LEFT;
        }
        return switch (code) {
            case KeyEvent.KEYCODE_DPAD_LEFT -> col > 0 ? i - 1 : -1;
            case KeyEvent.KEYCODE_DPAD_RIGHT -> col < cols - 1 && i + 1 < n ? i + 1 : -1;
            case KeyEvent.KEYCODE_DPAD_UP -> row > 0 ? i - cols : -1;
            case KeyEvent.KEYCODE_DPAD_DOWN -> i + cols < n ? i + cols : (row < lastRow ? n - 1 : -1);
            default -> -1;
        };
    }

    /** Focus the item nearest to a screen point; NaN coordinates mean "the remembered item". */
    boolean focusEntering(float x, float y) {
        List<View> items = focusables();
        if (items.isEmpty()) return false;
        if (Float.isNaN(x) || Float.isNaN(y)) {
            int i = last >= 0 && last < items.size() ? last : 0;
            return items.get(i).requestFocus();
        }
        View best = null;
        double bestD = Double.MAX_VALUE;
        int[] loc = new int[2];
        for (View v : items) {
            if (v.getVisibility() != VISIBLE || !v.getGlobalVisibleRect(tmp)) continue;
            v.getLocationOnScreen(loc);
            float cx = loc[0] + v.getWidth() / 2f, cy = loc[1] + v.getHeight() / 2f;
            // Horizontal distance dominates in rows; vertical in columns.
            double d = Math.hypot(Math.max(0, Math.abs(cx - x) - v.getWidth() / 2f), Math.max(0, Math.abs(cy - y) - v.getHeight() / 2f))
                    + 0.001 * Math.hypot(cx - x, cy - y);
            if (d < bestD) {
                bestD = d;
                best = v;
            }
        }
        if (best == null) best = items.get(last >= 0 && last < items.size() ? last : 0);
        return best.requestFocus();
    }
}
