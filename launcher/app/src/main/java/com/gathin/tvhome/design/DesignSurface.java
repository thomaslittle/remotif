package com.gathin.tvhome.design;

import android.content.Context;
import android.view.KeyEvent;
import android.view.View;
import android.widget.FrameLayout;

/**
 * The full-screen container a {@link DesignHost} renders into. Keys reach the focused widget
 * first; anything it leaves unhandled goes to the host's D-pad routing, so Android's global focus
 * search never jumps between widgets on its own.
 */
public final class DesignSurface extends FrameLayout {
    private DesignHost host;

    public DesignSurface(Context context) {
        super(context);
        setClipChildren(false);
        setClipToPadding(false);
        setBackgroundColor(0xFF000000);
        setDescendantFocusability(FOCUS_AFTER_DESCENDANTS);
    }

    void attach(DesignHost host) {
        this.host = host;
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        if (host != null) host.keyArrived(event);
        if (super.dispatchKeyEvent(event)) return true;
        return host != null && host.routeKey(event);
    }

    @Override
    public void requestChildFocus(View child, View focused) {
        super.requestChildFocus(child, focused);
        if (host != null) host.onFocused(focused);
    }

    @Override
    protected void onSizeChanged(int w, int h, int oldw, int oldh) {
        super.onSizeChanged(w, h, oldw, oldh);
        if (host != null && w > 0 && h > 0) host.onSurfaceSize(w, h);
    }
}
