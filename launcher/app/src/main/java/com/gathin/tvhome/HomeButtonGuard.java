package com.gathin.tvhome;

import android.Manifest;
import android.content.ComponentName;
import android.content.ContentResolver;
import android.content.Context;
import android.content.pm.PackageManager;
import android.provider.Settings;
import android.util.Log;

import com.gathin.tvhome.core.home.HomeButton;

/**
 * Keeps {@link HomeKeyService} switched on.
 *
 * <p>Android can quietly drop an accessibility service from the enabled list (a crash, a
 * background cleanup, an update). When that happens the Home button goes back to the stock Google
 * TV launcher. If Remotif on the computer granted {@code WRITE_SECURE_SETTINGS} during Apply,
 * the launcher puts its own entry back; otherwise it can only tell you (see {@link MainActivity}).
 * Other apps' entries are never touched.
 */
public final class HomeButtonGuard {

    private static final String TAG = "HomeButtonGuard";

    private HomeButtonGuard() {
    }

    static String component(Context context) {
        return new ComponentName(context, HomeKeyService.class).flattenToString();
    }

    /** True when the Home button service is in the enabled list and accessibility is on. */
    public static boolean isOn(Context context) {
        ContentResolver cr = context.getContentResolver();
        String services = Settings.Secure.getString(cr, Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES);
        int enabled = Settings.Secure.getInt(cr, Settings.Secure.ACCESSIBILITY_ENABLED, 0);
        return enabled == 1 && HomeButton.isEnabled(services, component(context));
    }

    /** Switches the service back on if it fell off and we are allowed to. Returns whether it is on. */
    public static boolean ensureOn(Context context) {
        if (isOn(context)) return true;
        if (context.checkSelfPermission(Manifest.permission.WRITE_SECURE_SETTINGS)
                != PackageManager.PERMISSION_GRANTED) {
            Log.w(TAG, "Home button service is off and this TV did not grant WRITE_SECURE_SETTINGS");
            return false;
        }
        ContentResolver cr = context.getContentResolver();
        try {
            String services = Settings.Secure.getString(cr, Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES);
            Settings.Secure.putString(cr, Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES,
                    HomeButton.withService(services, component(context)));
            Settings.Secure.putInt(cr, Settings.Secure.ACCESSIBILITY_ENABLED, 1);
            Log.i(TAG, "Home button service was off; switched it back on");
        } catch (SecurityException e) {
            Log.w(TAG, "could not switch the Home button service back on", e);
            return false;
        }
        return isOn(context);
    }
}
