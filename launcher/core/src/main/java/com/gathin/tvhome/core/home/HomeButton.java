package com.gathin.tvhome.core.home;

import java.util.ArrayList;
import java.util.List;

/**
 * Pure rules for keeping the Home button on Remotif.
 *
 * <p>Android stores enabled accessibility services as one colon-separated secure setting, and it
 * can quietly drop entries (a crash, a background cleanup, an update). These helpers read and
 * rebuild that list without touching anyone else's entries. They have no Android dependencies, so
 * they run in the plain JVM tests.
 */
public final class HomeButton {

    /** How long after the launcher pauses a screensaver start still counts as "started from Home". */
    public static final long DREAM_HANDOFF_MS = 5_000L;

    private HomeButton() {
    }

    /** True when {@code component} ("pkg/full.ClassName") is in the enabled-services setting. */
    public static boolean isEnabled(String setting, String component) {
        String want = normalize(component);
        if (want == null) return false;
        for (String entry : entries(setting)) {
            if (want.equals(normalize(entry))) return true;
        }
        return false;
    }

    /** The setting with {@code component} appended, keeping every other entry in its order. */
    public static String withService(String setting, String component) {
        List<String> out = entries(setting);
        if (!isEnabled(setting, component)) out.add(component);
        return String.join(":", out);
    }

    /**
     * Whether ending the screensaver should bring Remotif back to the front: only when Remotif
     * was the thing on screen when the screensaver started. If you were in an app, you go back to it.
     *
     * @param launcherResumed whether the launcher is still resumed (older Androids keep it resumed
     *                        under the screensaver)
     * @param launcherPausedAt elapsed-realtime ms when the launcher last paused, or 0 if never
     * @param dreamStartedAt elapsed-realtime ms when the screensaver attached
     */
    public static boolean shouldReturnHome(boolean launcherResumed, long launcherPausedAt, long dreamStartedAt) {
        if (launcherResumed) return true;
        if (launcherPausedAt <= 0) return false;
        long gap = dreamStartedAt - launcherPausedAt;
        return gap >= 0 && gap <= DREAM_HANDOFF_MS;
    }

    private static List<String> entries(String setting) {
        List<String> out = new ArrayList<>();
        if (setting == null) return out;
        for (String s : setting.split(":")) {
            String t = s.trim();
            if (!t.isEmpty() && !t.equals("null")) out.add(t);
        }
        return out;
    }

    /** Expands the short "pkg/.Cls" form so both spellings compare equal. */
    private static String normalize(String component) {
        if (component == null) return null;
        int slash = component.indexOf('/');
        if (slash <= 0 || slash == component.length() - 1) return null;
        String pkg = component.substring(0, slash);
        String cls = component.substring(slash + 1);
        return pkg + "/" + (cls.startsWith(".") ? pkg + cls : cls);
    }
}
