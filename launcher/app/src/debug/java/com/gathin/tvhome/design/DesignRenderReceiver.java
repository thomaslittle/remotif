package com.gathin.tvhome.design;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/**
 * Debug-only, DUMP-protected one-shot render probe. ADB shell pushes a draft and broadcasts this
 * receiver; it renders on a private VirtualDisplay and writes a lossless PNG plus a sidecar. It
 * never writes {@code remotif_design}, changes HOME, or takes over the physical display.
 */
public final class DesignRenderReceiver extends BroadcastReceiver {
    public static final String ACTION = "com.gathin.tvhome.design.RENDER_PROBE";

    @Override
    public void onReceive(Context context, Intent intent) {
        if (!ACTION.equals(intent.getAction())) return;
        PendingResult pending = goAsync();
        DesignRenderProbe.render(context, intent, pending);
    }
}
