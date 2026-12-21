package com.gathin.tvhome.media;

import java.util.List;
import java.util.Objects;

/** Deterministic selection independent of Android's session enumeration order. */
public final class MediaSelection {
    private MediaSelection() {}

    public static MediaSnapshot choose(List<MediaSnapshot> candidates, String previousSessionId) {
        Objects.requireNonNull(candidates, "candidates");
        MediaSnapshot best = null;
        for (MediaSnapshot candidate : candidates) {
            if (candidate == null || candidate.access != MediaSnapshot.Access.AVAILABLE
                    || candidate.state == MediaSnapshot.State.STOPPED || candidate.sessionId.isEmpty()) {
                continue;
            }
            if (best == null || better(candidate, best, previousSessionId)) best = candidate;
        }
        // Access status is supplied by the observer, not inferred from an empty session list.
        return best == null ? MediaSnapshot.empty(MediaSnapshot.Access.AVAILABLE, 0) : best;
    }

    private static boolean better(MediaSnapshot candidate, MediaSnapshot best, String previous) {
        if (candidate.state != best.state) return candidate.state == MediaSnapshot.State.PLAYING;
        boolean candidatePrevious = candidate.sessionId.equals(previous);
        boolean bestPrevious = best.sessionId.equals(previous);
        if (candidatePrevious != bestPrevious) return candidatePrevious;
        if (candidate.observedAtMs != best.observedAtMs) return candidate.observedAtMs > best.observedAtMs;
        return candidate.sessionId.compareTo(best.sessionId) < 0;
    }
}
