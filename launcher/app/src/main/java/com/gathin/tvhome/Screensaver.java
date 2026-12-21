package com.gathin.tvhome;

import android.content.Context;
import android.content.Intent;
import android.content.ComponentName;
import android.content.ActivityNotFoundException;
import android.content.pm.ActivityInfo;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageManager;
import android.util.Log;

/** Starts Android's existing current-dream entry point, without selecting/enabling a dream or grants. */
final class Screensaver {
    private Screensaver() {}
    static boolean start(Context context) {
        ComponentName component=new ComponentName("com.android.systemui","com.android.systemui.Somnambulator");
        try {
            ActivityInfo info=context.getPackageManager().getActivityInfo(component,0);
            if (!info.enabled || !info.exported || info.applicationInfo==null || !info.applicationInfo.enabled
                    || (info.applicationInfo.flags & (ApplicationInfo.FLAG_SYSTEM|ApplicationInfo.FLAG_UPDATED_SYSTEM_APP))==0
                    || (info.permission!=null && context.checkSelfPermission(info.permission)!=PackageManager.PERMISSION_GRANTED)) return false;
            Intent intent=new Intent(Intent.ACTION_MAIN).setComponent(component)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK|Intent.FLAG_ACTIVITY_EXCLUDE_FROM_RECENTS);
            context.startActivity(intent);
            return true;
        } catch (PackageManager.NameNotFoundException|ActivityNotFoundException|SecurityException e) {
            Log.w("Screensaver","The existing system screensaver entry point is unavailable",e);
            return false;
        }
    }
}
