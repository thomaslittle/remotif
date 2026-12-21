package com.gathin.tvhome.companion;

import android.accessibilityservice.AccessibilityService;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.view.KeyEvent;

import com.gathin.tvhome.HomeKeyService;
import com.gathin.tvhome.MainActivity;
import com.gathin.tvhome.design.AppliedDesign;
import com.google.gson.JsonArray;
import com.google.gson.JsonObject;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * What the launcher can honestly do from the phone: open an installed TV app, and move focus or
 * take Back/Home/Recents while Remotif itself is in front. Back, Home and Recents use the
 * AccessibilityService the launcher already ships; there is no system-wide key injection, no
 * package install, no debloat and no capture path on the TV without those permissions.
 */
public final class CompanionControls {
    private CompanionControls() {}

    /** The keys this build accepts, in the order the phone shows them. */
    public static final List<String> KEYS =
            Collections.unmodifiableList(java.util.Arrays.asList(
                    "up", "down", "left", "right", "ok", "back", "home", "recents"));

    public static JsonObject permissions(Context context) {
        JsonObject json = new JsonObject();
        json.addProperty("write_settings", AppliedDesign.canWriteSettings(context));
        json.addProperty("accessibility", HomeKeyService.available());
        json.addProperty("launch_apps", true);
        json.addProperty("system_input", false);
        return json;
    }

    public static JsonArray keys() {
        JsonArray array = new JsonArray();
        for (String key : KEYS) array.add(key);
        return array;
    }

    /** Launchable TV apps, sorted by label. */
    public static List<App> apps(Context context) {
        PackageManager pm = context.getPackageManager();
        Map<String, String> found = new LinkedHashMap<>();
        for (String category : new String[]{Intent.CATEGORY_LEANBACK_LAUNCHER, Intent.CATEGORY_LAUNCHER}) {
            Intent intent = new Intent(Intent.ACTION_MAIN).addCategory(category);
            List<ResolveInfo> resolved = pm.queryIntentActivities(intent, 0);
            for (ResolveInfo info : resolved) {
                if (info.activityInfo == null || info.activityInfo.packageName == null) continue;
                String pkg = info.activityInfo.packageName;
                if (pkg.equals(context.getPackageName())) continue;
                String label = String.valueOf(info.loadLabel(pm));
                found.putIfAbsent(pkg, label);
            }
        }
        List<App> apps = new ArrayList<>();
        for (Map.Entry<String, String> entry : found.entrySet()) {
            apps.add(new App(entry.getKey(), entry.getValue()));
        }
        apps.sort((a, b) -> a.label.compareToIgnoreCase(b.label));
        return apps;
    }

    public static final class App {
        public final String packageName;
        public final String label;

        App(String packageName, String label) {
            this.packageName = packageName;
            this.label = label;
        }
    }

    public static final class Outcome {
        public final boolean ok;
        public final String code;
        public final String message;

        Outcome(boolean ok, String code, String message) {
            this.ok = ok;
            this.code = code;
            this.message = message;
        }
    }

    /** Runs one allowlisted key. Never accepts a package name or a shell command. */
    public static Outcome perform(Context context, String key) {
        if (key == null) return new Outcome(false, "bad_key", "Choose one of the listed keys.");
        switch (key) {
            case "up":
            case "down":
            case "left":
            case "right":
            case "ok": {
                if (!MainActivity.isForeground()) {
                    return new Outcome(false, "not_foreground",
                            "D-pad keys move focus inside Remotif Home. Bring the Home screen forward, or open an app first.");
                }
                int code = switch (key) {
                    case "up" -> KeyEvent.KEYCODE_DPAD_UP;
                    case "down" -> KeyEvent.KEYCODE_DPAD_DOWN;
                    case "left" -> KeyEvent.KEYCODE_DPAD_LEFT;
                    case "right" -> KeyEvent.KEYCODE_DPAD_RIGHT;
                    default -> KeyEvent.KEYCODE_DPAD_CENTER;
                };
                boolean sent = MainActivity.dispatchRemoteKey(code);
                return sent
                        ? new Outcome(true, "launcher", "Sent to Remotif Home.")
                        : new Outcome(false, "not_foreground", "Remotif Home is not in front.");
            }
            case "back": {
                if (HomeKeyService.performGlobal(AccessibilityService.GLOBAL_ACTION_BACK)) {
                    return new Outcome(true, "accessibility", "Back sent.");
                }
                if (MainActivity.dispatchRemoteKey(KeyEvent.KEYCODE_BACK)) {
                    return new Outcome(true, "launcher", "Back sent to Remotif Home.");
                }
                return new Outcome(false, "accessibility_off",
                        "Turn on Remotif under Settings > Accessibility on the TV to send Back from another app.");
            }
            case "home": {
                if (HomeKeyService.performGlobal(AccessibilityService.GLOBAL_ACTION_HOME)) {
                    return new Outcome(true, "accessibility", "Home sent.");
                }
                Intent intent = new Intent(context, MainActivity.class);
                intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK
                        | Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP);
                try {
                    context.startActivity(intent);
                    return new Outcome(true, "launcher", "Remotif Home brought forward.");
                } catch (RuntimeException e) {
                    return new Outcome(false, "unavailable", "This TV would not bring Home forward.");
                }
            }
            case "recents": {
                if (HomeKeyService.performGlobal(AccessibilityService.GLOBAL_ACTION_RECENTS)) {
                    return new Outcome(true, "accessibility", "Recents sent.");
                }
                return new Outcome(false, "accessibility_off",
                        "Recents needs Remotif enabled under Settings > Accessibility on the TV.");
            }
            default:
                return new Outcome(false, "unsupported_key",
                        "That key is not available from the TV companion. Volume, media and power stay in the desktop app.");
        }
    }

    /** Starts one installed app by exact package name. */
    public static Outcome launch(Context context, String packageName) {
        if (packageName == null || !packageName.matches("[A-Za-z0-9_.]{3,200}")) {
            return new Outcome(false, "bad_package", "That is not a package name.");
        }
        PackageManager pm = context.getPackageManager();
        Intent intent = pm.getLeanbackLaunchIntentForPackage(packageName);
        if (intent == null) intent = pm.getLaunchIntentForPackage(packageName);
        if (intent == null) {
            return new Outcome(false, "not_installed", "That app is not installed on this TV.");
        }
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        try {
            context.startActivity(intent);
            return new Outcome(true, "launched", "Opening on the TV.");
        } catch (RuntimeException e) {
            return new Outcome(false, "unavailable", "This TV would not open that app.");
        }
    }
}
