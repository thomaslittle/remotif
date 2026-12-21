package com.gathin.tvhome;

/**
 * Whether the launcher was the screen in front, so the screensaver knows where to go when it ends.
 * Written by {@link MainActivity}, read by {@link TvHomeDream}; both run in this app's process.
 */
final class LauncherForeground {
    static volatile boolean resumed;
    /** {@code SystemClock.elapsedRealtime()} at the last pause, or 0. */
    static volatile long pausedAt;

    private LauncherForeground() {
    }
}
