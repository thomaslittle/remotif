package com.gathin.tvhome.core.home;

/** One Home-root Back handoff, with a short guard against the wake/return gesture bouncing back. */
public final class HomeBack {
    private static final long RESUME_GUARD_MS=500;
    private long readyAt=Long.MAX_VALUE;
    private boolean pending;
    public void resumed(long now) {pending=false;readyAt=now+RESUME_GUARD_MS;}
    public boolean request(long now,boolean homeRoot) {
        if (!homeRoot || pending || now<readyAt) return false;
        pending=true;return true;
    }
    public void failed() {pending=false;}
}
