package com.gathin.tvhome.media;

import java.util.Objects;

/** TV-owned metadata only: no artwork bytes, source URI, credentials or progress position. */
public final class MediaSnapshot {
    public enum State { PLAYING, PAUSED, STOPPED }
    public enum Access { DISABLED, AVAILABLE, UNAVAILABLE, REVOKED }

    public final long revision;
    public final String sessionId;
    public final String packageName;
    public final String title;
    public final String artist;
    public final String artworkId;
    public final State state;
    public final Access access;
    public final long observedAtMs;

    public MediaSnapshot(long revision, String sessionId, String packageName, String title,
            String artist, String artworkId, State state, Access access, long observedAtMs) {
        Objects.requireNonNull(state, "state");
        this.access = Objects.requireNonNull(access, "access");
        this.revision = revision;
        this.observedAtMs = observedAtMs;
        // Inaccessible or stopped media must not keep stale metadata in local or paired state.
        boolean visible = access == Access.AVAILABLE && state != State.STOPPED;
        this.state = visible ? state : State.STOPPED;
        this.sessionId = visible ? present(sessionId) : "";
        this.packageName = visible ? present(packageName) : "";
        this.title = visible ? present(title) : "";
        this.artist = visible ? present(artist) : "";
        this.artworkId = visible ? present(artworkId) : "";
    }

    public static MediaSnapshot empty(Access access, long observedAtMs) {
        return new MediaSnapshot(0, "", "", "", "", "", State.STOPPED, access, observedAtMs);
    }

    MediaSnapshot withRevision(long revision) {
        return new MediaSnapshot(revision, sessionId, packageName, title, artist, artworkId,
                state, access, observedAtMs);
    }

    boolean sameContent(MediaSnapshot other) {
        return state == other.state && access == other.access
                && sessionId.equals(other.sessionId) && packageName.equals(other.packageName)
                && title.equals(other.title) && artist.equals(other.artist)
                && artworkId.equals(other.artworkId);
    }

    private static String present(String value) {
        return value == null ? "" : value;
    }
}
