package com.gathin.tvhome.media;

import static org.junit.Assert.*;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.function.Consumer;
import org.junit.Test;

public class MediaObserverTest {
    static MediaSnapshot value(String id, MediaSnapshot.State state, String art) {
        return new MediaSnapshot(0, id, "app", "title", "artist", art, state,
                MediaSnapshot.Access.AVAILABLE, 5);
    }
    static final class Session implements MediaObserver.Session {
        final String id; MediaSnapshot value; final List<Runnable> listeners = new ArrayList<>();
        Session(String id, MediaSnapshot.State state) { this.id = id; value = value(id, state, "art-" + id); }
        public String id() { return id; }
        public MediaSnapshot snapshot() { return value; }
        public Runnable subscribe(Runnable listener) { listeners.add(listener); return () -> listeners.remove(listener); }
        void emit() { for (Runnable r : new ArrayList<>(listeners)) r.run(); }
    }
    static final class Backend implements MediaObserver.Backend {
        MediaSnapshot.Access access = MediaSnapshot.Access.AVAILABLE;
        final List<Runnable> accessListeners = new ArrayList<>();
        final List<Consumer<List<MediaObserver.Session>>> sessionListeners = new ArrayList<>();
        List<MediaObserver.Session> sessions = new ArrayList<>(); int subscriptions;
        public MediaSnapshot.Access access() { return access; }
        public Runnable watchAccess(Runnable callback) {
            accessListeners.add(callback); return () -> accessListeners.remove(callback);
        }
        public Runnable watchSessions(Consumer<List<MediaObserver.Session>> callback) {
            subscriptions++; sessionListeners.add(callback); callback.accept(sessions);
            return () -> sessionListeners.remove(callback);
        }
        void access(MediaSnapshot.Access next) {
            access = next; for (Runnable r : new ArrayList<>(accessListeners)) r.run();
        }
        void sessions(MediaObserver.Session... next) {
            sessions = Arrays.asList(next);
            for (Consumer<List<MediaObserver.Session>> c : new ArrayList<>(sessionListeners)) c.accept(sessions);
        }
    }
    static final class Fixture {
        final Backend backend = new Backend(); int clears;
        final MediaObserver observer = new MediaObserver(backend, () -> clears++, () -> 100L);
        final List<MediaSnapshot> received = new ArrayList<>();
        void start() { observer.setEnabled(true); observer.start(received::add); }
        MediaSnapshot last() { return received.get(received.size() - 1); }
    }
    @Test public void disabledOrUnavailableAccessNeverSubscribesToSessions() {
        Fixture f = new Fixture(); f.observer.start(f.received::add);
        assertEquals(MediaSnapshot.Access.DISABLED, f.last().access); assertEquals(0, f.backend.subscriptions);
        f.backend.access(MediaSnapshot.Access.UNAVAILABLE); f.observer.setEnabled(true);
        assertEquals(MediaSnapshot.Access.UNAVAILABLE, f.last().access); assertEquals(0, f.backend.subscriptions);
        f.backend.access(MediaSnapshot.Access.REVOKED);
        assertEquals(MediaSnapshot.Access.REVOKED, f.last().access); assertEquals(0, f.backend.subscriptions);
    }
    @Test public void losingAccessClearsSharedArtworkMetadataAndEveryCallback() {
        Fixture f = new Fixture(); Session s = new Session("s", MediaSnapshot.State.PLAYING);
        f.backend.sessions(s); f.start(); int before = f.clears;
        Runnable stale = s.listeners.get(0);
        f.backend.access(MediaSnapshot.Access.REVOKED);
        assertTrue(f.clears > before); assertEquals("", f.last().title); assertEquals("", f.last().artworkId);
        assertEquals(MediaSnapshot.Access.REVOKED, f.last().access);
        assertTrue(s.listeners.isEmpty()); assertTrue(f.backend.sessionListeners.isEmpty());
        int count = f.received.size(); stale.run(); assertEquals(count, f.received.size());
    }
    @Test public void unchangedProgressEmitsNothingAndStartsZeroNewDecodes() {
        Fixture f = new Fixture(); Session s = new Session("s", MediaSnapshot.State.PLAYING); f.backend.sessions(s);
        MediaArtworkTest.Queue work = new MediaArtworkTest.Queue(), delivery = new MediaArtworkTest.Queue();
        int[] decodes = {0};
        MediaArtwork artwork = new MediaArtwork((id, art) -> MediaArtwork.Source.stream(() -> null), work, delivery,
                (source, cancel) -> { decodes[0]++; return new MediaArtworkTest.Image(2, 2, 16); });
        MediaStore store = new MediaStore();
        store.subscribe(snapshot -> { if (!snapshot.artworkId.isEmpty())
            artwork.request(snapshot.sessionId, snapshot.artworkId, snapshot.revision, r -> {}); });
        f.observer.setEnabled(true); f.observer.start(store::update); work.run(); delivery.run();
        assertEquals(1, decodes[0]); long revision = store.snapshot().revision;
        for (int i = 0; i < 100; i++) s.emit(); work.run(); delivery.run();
        assertEquals(1, decodes[0]); assertEquals(revision, store.snapshot().revision);
    }
    @Test public void repeatedStartStopLeavesZeroListenersAndStopsTruthfully() {
        Fixture f = new Fixture(); Session s = new Session("s", MediaSnapshot.State.PLAYING); f.backend.sessions(s);
        for (int i = 0; i < 20; i++) {
            f.start(); f.observer.start(f.received::add);
            assertEquals(1, s.listeners.size()); assertEquals(1, f.backend.sessionListeners.size());
            f.observer.stop(); f.observer.stop();
            assertTrue(s.listeners.isEmpty()); assertTrue(f.backend.sessionListeners.isEmpty());
            assertTrue(f.backend.accessListeners.isEmpty()); assertEquals(MediaSnapshot.Access.DISABLED, f.last().access);
        }
    }
    @Test public void sessionsAreDeterministicAndRemovedSessionsReleaseListeners() {
        Fixture f = new Fixture(); Session playing = new Session("p", MediaSnapshot.State.PLAYING);
        Session paused = new Session("q", MediaSnapshot.State.PAUSED);
        f.backend.sessions(paused, playing); f.start(); assertEquals("p", f.last().sessionId);
        f.backend.sessions(paused); assertTrue(playing.listeners.isEmpty()); assertEquals("q", f.last().sessionId);
        f.backend.sessions(); assertTrue(paused.listeners.isEmpty()); assertEquals(MediaSnapshot.State.STOPPED, f.last().state);
        assertEquals(MediaSnapshot.Access.AVAILABLE, f.last().access);
    }
    @Test public void missingArtworkDoesNotBecomePermissionFailure() {
        Fixture f = new Fixture(); Session s = new Session("s", MediaSnapshot.State.PLAYING);
        s.value = value("s", MediaSnapshot.State.PLAYING, ""); f.backend.sessions(s); f.start();
        assertEquals(MediaSnapshot.Access.AVAILABLE, f.last().access); assertEquals("", f.last().artworkId);
        assertEquals(MediaSnapshot.State.PLAYING, f.last().state);
    }
    @Test public void stopCancelsArtworkAndOldSessionListCannotReattach() {
        Fixture f = new Fixture(); Session s = new Session("s", MediaSnapshot.State.PLAYING);
        f.backend.sessions(s); f.start(); Consumer<List<MediaObserver.Session>> stale = f.backend.sessionListeners.get(0);
        int clears = f.clears; f.observer.stop(); stale.accept(Arrays.asList(s));
        assertTrue(f.clears > clears); assertTrue(s.listeners.isEmpty());
        assertEquals(MediaSnapshot.Access.DISABLED, f.last().access);
    }
    @Test public void stoppedProgressCallbacksRemainSemanticallyQuiet() {
        Fixture f = new Fixture(); Session s = new Session("s", MediaSnapshot.State.PLAYING);
        s.value = MediaSnapshot.empty(MediaSnapshot.Access.AVAILABLE, 0);
        f.backend.sessions(s); f.start(); int count = f.received.size();
        for (int i = 0; i < 100; i++) s.emit();
        assertEquals(count, f.received.size());
    }
    @Test public void registrationFailureOnChangedListReleasesExistingCallbacks() {
        Fixture f = new Fixture(); Session s = new Session("s", MediaSnapshot.State.PLAYING);
        f.backend.sessions(s); f.start();
        MediaObserver.Session broken = new MediaObserver.Session() {
            public String id() { return "broken"; }
            public MediaSnapshot snapshot() { return value("broken", MediaSnapshot.State.PLAYING, "a"); }
            public Runnable subscribe(Runnable changed) { throw new SecurityException(); }
        };
        f.backend.sessions(s, broken);
        assertTrue(s.listeners.isEmpty()); assertTrue(f.backend.sessionListeners.isEmpty());
        assertEquals(MediaSnapshot.Access.REVOKED, f.last().access);
    }
    @Test public void revocationCancelsActualSharedPipelineBeforeQueuedDelivery() {
        Backend backend = new Backend(); Session session = new Session("s", MediaSnapshot.State.PLAYING);
        backend.sessions(session);
        MediaArtworkTest.Queue work = new MediaArtworkTest.Queue(), delivery = new MediaArtworkTest.Queue();
        MediaArtwork artwork = new MediaArtwork((id, art) -> MediaArtwork.Source.stream(() -> null), work, delivery,
                (source, cancel) -> new MediaArtworkTest.Image(2, 2, 16));
        List<MediaArtwork.Result> images = new ArrayList<>();
        MediaObserver observer = new MediaObserver(backend, artwork::clear, () -> 2);
        observer.setEnabled(true);
        observer.start(snapshot -> { if (!snapshot.artworkId.isEmpty())
            artwork.request(snapshot.sessionId, snapshot.artworkId, 1, images::add); });
        work.run(); backend.access(MediaSnapshot.Access.REVOKED); delivery.run();
        assertTrue(images.isEmpty());
    }
    @Test public void returningAccessResubscribesExactlyOnceAndDisablingReleasesIt() {
        Fixture f = new Fixture(); Session s = new Session("s", MediaSnapshot.State.PLAYING);
        f.backend.sessions(s); f.start(); f.backend.access(MediaSnapshot.Access.REVOKED);
        f.backend.access(MediaSnapshot.Access.AVAILABLE); f.backend.access(MediaSnapshot.Access.AVAILABLE);
        assertEquals(2, f.backend.subscriptions); assertEquals(1, s.listeners.size());
        f.observer.setEnabled(false); assertTrue(s.listeners.isEmpty());
        assertTrue(f.backend.sessionListeners.isEmpty()); assertEquals(MediaSnapshot.Access.DISABLED, f.last().access);
    }
}
