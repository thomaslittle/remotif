package com.gathin.tvhome;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

import com.gathin.tvhome.companion.CompanionService;

/** After a reboot or an app update, puts the Home button service back if Android dropped it. */
public class HomeButtonReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        String action = intent.getAction();
        if (Intent.ACTION_BOOT_COMPLETED.equals(action)
                || Intent.ACTION_MY_PACKAGE_REPLACED.equals(action)) {
            HomeButtonGuard.ensureOn(context);
            CompanionService.startIfEnabled(context);
        }
    }
}
