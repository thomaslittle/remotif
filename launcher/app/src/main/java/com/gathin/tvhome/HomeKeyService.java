package com.gathin.tvhome;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.AccessibilityServiceInfo;
import android.content.Intent;
import android.os.SystemClock;
import android.os.Handler;
import android.os.Looper;
import android.view.accessibility.AccessibilityNodeInfo;
import android.util.Log;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityEvent;

import com.gathin.tvhome.companion.CompanionActivity;

import java.util.Arrays;
import java.util.HashSet;
import java.util.Set;

/**
 * Keeps the Home button on this launcher.
 *
 * <p>Sony's BRAVIA framework routes the Home key to the stock Google TV launcher
 * ({@code com.google.android.apps.tv.launcherx}), which declares intent priority 2. Neither the
 * {@code android.app.role.HOME} role holder nor a higher {@code android:priority} on our own HOME
 * filter overrides that, and disabling the stock launcher lands the key on a factory test app
 * ({@code com.google.android.tungsten.setupwraith}). This is the same situation the Projectivy
 * launcher works around with an accessibility service.
 *
 * <p>Two mechanisms, because the remote's Home key is not always delivered through the filterable
 * input pipeline on this firmware:
 * <ol>
 *   <li>key filtering - consume {@code KEYCODE_HOME} and bring ourselves forward;</li>
 *   <li>watch for the stock launcher becoming the foreground window and take the foreground back.
 *       This is what actually fires on BRAVIA.</li>
 * </ol>
 *
 * <p>Enabled by the user in Settings -> Accessibility, or over adb:
 * <pre>
 * settings put secure enabled_accessibility_services \
 *     dev.remotif.launcher/com.gathin.tvhome.HomeKeyService
 * settings put secure accessibility_enabled 1
 * </pre>
 *
 * <p>Android can switch this service off on its own. {@link HomeButtonGuard} turns it back on when
 * it can, and the screensaver returns to the launcher by itself, so Home does not depend on this
 * service alone.
 */
public class HomeKeyService extends AccessibilityService {

    private static final String TAG = "HomeKeyService";

    /** Homes to take the foreground back from. Deliberately only the stock TV launcher: Settings
     *  and the other fallbacks are legitimate things to be in. */
    private static final Set<String> STOCK_HOMES = new HashSet<>(Arrays.asList(
            "com.google.android.apps.tv.launcherx"));

    /** Guards against ping-ponging if the stock launcher is somehow re-shown immediately. */
    private static final long MIN_INTERVAL_MS = 700L;

    /** The connected service, so the phone companion can ask for a system-level action. */
    private static volatile HomeKeyService instance;

    private long lastPullForward;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private final Runnable recoverHome = () -> {
        AccessibilityNodeInfo root = getRootInActiveWindow();
        if (root == null) return;
        CharSequence pkg = root.getPackageName();
        boolean stockHome = pkg != null && STOCK_HOMES.contains(pkg.toString());
        root.recycle();
        if (stockHome) pullForward("window");
    };

    /** True when the person has enabled this service, which is what system actions need. */
    public static boolean available() {
        return instance != null;
    }

    /**
     * Runs one AccessibilityService global action (Back, Home or Recents) on behalf of the
     * phone. Returns false when the service is off; nothing is injected any other way.
     */
    public static boolean performGlobal(int action) {
        HomeKeyService service = instance;
        if (service == null) return false;
        try {
            return service.performGlobalAction(action);
        } catch (RuntimeException e) {
            Log.w(TAG, "global action " + action + " failed", e);
            return false;
        }
    }

    @Override
    protected void onServiceConnected() {
        super.onServiceConnected();
        instance = this;
        AccessibilityServiceInfo info = getServiceInfo();
        if (info == null) return;
        info.eventTypes = AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED;
        info.flags |= AccessibilityServiceInfo.FLAG_REQUEST_FILTER_KEY_EVENTS;
        setServiceInfo(info);
    }

    @Override
    public boolean onKeyEvent(KeyEvent event) {
        if (event.getKeyCode() != KeyEvent.KEYCODE_HOME) return false;
        if (event.getAction() == KeyEvent.ACTION_UP) pullForward("key");
        return true;   // consumed, whichever action it was
    }

    @Override
    public void onAccessibilityEvent(AccessibilityEvent event) {
        if (event.getEventType() != AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED) return;
        CharSequence pkg = event.getPackageName();
        handler.removeCallbacks(recoverHome);
        if (pkg != null && STOCK_HOMES.contains(pkg.toString())) {
            // A stale stock-Home event can arrive during StreamActivity launch.
            // Recover only if Home is still the active window after the handoff.
            handler.postDelayed(recoverHome, 750);
        }
    }

    private void pullForward(String reason) {
        if (CompanionActivity.isVisible()) return;   // the person is reading the companion screen
        long now = SystemClock.uptimeMillis();
        if (now - lastPullForward < MIN_INTERVAL_MS) return;
        lastPullForward = now;
        Log.i(TAG, "taking the home screen back (" + reason + ")");
        Intent i = new Intent(this, MainActivity.class);
        i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK
                | Intent.FLAG_ACTIVITY_SINGLE_TOP
                | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        try {
            startActivity(i);
        } catch (Exception e) {
            Log.w(TAG, "could not start the launcher", e);
        }
    }

    @Override
    public void onInterrupt() {
    }

    @Override
    public void onDestroy() {
        handler.removeCallbacks(recoverHome);
        if (instance == this) instance = null;
        super.onDestroy();
    }
}
