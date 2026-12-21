package com.gathin.tvhome.media;

import android.app.NotificationManager;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ServiceInfo;
import android.database.ContentObserver;
import android.graphics.Bitmap;
import android.media.MediaMetadata;
import android.media.session.MediaController;
import android.media.session.MediaSession;
import android.media.session.MediaSessionManager;
import android.media.session.PlaybackState;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;

import java.io.IOException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.UUID;
import java.util.function.Consumer;
import java.util.function.LongSupplier;

/**
 * One callback-driven observer per runtime. All lifecycle methods, backend callbacks and
 * sink delivery run on one serial thread (Android main for AndroidBackend). No polling.
 * Enabled is an explicit runtime opt-in, independent of the OS notification-access grant.
 */
public final class MediaObserver {
    public interface Session {
        String id();
        MediaSnapshot snapshot();
        /** A removable metadata/state callback. No initial emission is required. */
        Runnable subscribe(Runnable changed);
    }
    public interface Backend {
        MediaSnapshot.Access access();
        Runnable watchAccess(Runnable changed);
        /** Emits the initial list and future changes; must undo partial registration on failure. */
        Runnable watchSessions(Consumer<List<Session>> changed);
    }

    private final Backend backend;
    private final Runnable clearArtwork;
    private final LongSupplier clock;
    private final Map<String, Binding> sessions = new LinkedHashMap<>();
    private boolean enabled, running, watching, published;
    private long lifecycle, epoch;
    private Runnable accessStop, sessionStop;
    private Consumer<MediaSnapshot> sink;
    private MediaSnapshot current = MediaSnapshot.empty(MediaSnapshot.Access.DISABLED, 0);

    public MediaObserver(Backend backend, Runnable clearArtwork, LongSupplier clock) {
        this.backend = Objects.requireNonNull(backend); this.clearArtwork = Objects.requireNonNull(clearArtwork);
        this.clock = Objects.requireNonNull(clock);
    }

    public void setEnabled(boolean enabled) {
        if (this.enabled == enabled) return;
        this.enabled = enabled;
        if (running) refreshAccess();
    }

    /** Idempotent until stop; the first sink owns this observation lifetime. */
    public void start(Consumer<MediaSnapshot> sink) {
        Objects.requireNonNull(sink);
        if (running) return;
        this.sink = sink; running = true; published = false; long life = ++lifecycle;
        try {
            Runnable remove = backend.watchAccess(() -> { if (running && life == lifecycle) refreshAccess(); });
            if (running && life == lifecycle) accessStop = remove; else remove.run();
            if (running && life == lifecycle) refreshAccess();
        } catch (RuntimeException unavailable) { inaccessible(MediaSnapshot.Access.UNAVAILABLE); }
    }

    /** Clears runtime-owned artwork as well as metadata; every removal handle is idempotent. */
    public void stop() {
        if (!running) return;
        running = false; lifecycle++; detachSessions();
        remove(accessStop); accessStop = null; clearArtwork.run();
        Consumer<MediaSnapshot> previous = sink; sink = null;
        current = MediaSnapshot.empty(MediaSnapshot.Access.DISABLED, clock.getAsLong());
        emit(previous, current);
    }

    private void refreshAccess() {
        MediaSnapshot.Access access;
        try { access = enabled ? backend.access() : MediaSnapshot.Access.DISABLED; }
        catch (SecurityException revoked) { access = MediaSnapshot.Access.REVOKED; }
        catch (RuntimeException unavailable) { access = MediaSnapshot.Access.UNAVAILABLE; }
        if (access != MediaSnapshot.Access.AVAILABLE) { inaccessible(access); return; }
        if (watching) return;
        watching = true; long subscription = ++epoch;
        try {
            Runnable remove = backend.watchSessions(list -> {
                if (!running || !watching || epoch != subscription) return;
                try { replaceSessions(list, subscription); }
                catch (SecurityException revoked) { inaccessible(MediaSnapshot.Access.REVOKED); }
                catch (RuntimeException unavailable) { inaccessible(MediaSnapshot.Access.UNAVAILABLE); }
            });
            if (running && watching && epoch == subscription) sessionStop = remove; else remove.run();
        } catch (SecurityException revoked) { inaccessible(MediaSnapshot.Access.REVOKED); }
        catch (RuntimeException unavailable) { inaccessible(MediaSnapshot.Access.UNAVAILABLE); }
    }

    private void inaccessible(MediaSnapshot.Access access) {
        detachSessions(); clearArtwork.run();
        publish(MediaSnapshot.empty(access, clock.getAsLong()));
    }

    private void detachSessions() {
        watching = false; epoch++;
        Runnable old = sessionStop; sessionStop = null; remove(old);
        for (Binding binding : new ArrayList<>(sessions.values())) binding.close();
        sessions.clear();
    }

    private void replaceSessions(List<Session> incoming, long subscription) {
        Map<String, Session> next = new LinkedHashMap<>();
        if (incoming != null) for (Session session : incoming) {
            if (session != null && session.id() != null && !session.id().isEmpty()) next.put(session.id(), session);
        }
        for (Binding old : new ArrayList<>(sessions.values())) {
            if (next.get(old.session.id()) != old.session) { sessions.remove(old.session.id()); old.close(); }
        }
        for (Session session : next.values()) {
            if (!running || !watching || epoch != subscription) return;
            if (sessions.containsKey(session.id())) continue;
            Binding binding = new Binding(session); sessions.put(session.id(), binding);
            Runnable remove = session.subscribe(() -> {
                if (binding.active && running && watching && epoch == subscription) select();
            });
            if (binding.active && running && watching && epoch == subscription) binding.remove = remove;
            else remove.run();
        }
        if (running && watching && epoch == subscription) select();
    }

    private void select() {
        try {
            List<MediaSnapshot> candidates = new ArrayList<>();
            for (Binding binding : sessions.values()) candidates.add(binding.session.snapshot());
            MediaSnapshot selected = MediaSelection.choose(candidates, current.sessionId);
            if (selected.state == MediaSnapshot.State.STOPPED && !current.sessionId.isEmpty()) clearArtwork.run();
            publish(selected);
        } catch (SecurityException revoked) { inaccessible(MediaSnapshot.Access.REVOKED); }
        catch (RuntimeException unavailable) { inaccessible(MediaSnapshot.Access.UNAVAILABLE); }
    }

    private void publish(MediaSnapshot value) {
        if (published && current.sameContent(value)) return;
        published = true; current = value;
        emit(sink, value);
    }
    private static void emit(Consumer<MediaSnapshot> target, MediaSnapshot value) {
        if (target != null) try { target.accept(value); } catch (RuntimeException ignored) { }
    }
    private static void remove(Runnable remove) {
        if (remove != null) try { remove.run(); } catch (RuntimeException ignored) { }
    }
    private static final class Binding {
        final Session session; boolean active = true; Runnable remove;
        Binding(Session session) { this.session = session; }
        void close() { active = false; MediaObserver.remove(remove); remove = null; }
    }

    /**
     * Session artwork adapter. Local content and public HTTPS remain separate access paths.
     * No notification content or private storage access.
     * Construct once with application context; pass this same object to MediaArtwork.
     * All methods except resolve run on Android main. resolve runs on the artwork worker.
     */
    public static final class AndroidBackend implements Backend, MediaArtwork.SourceResolver {
        private final Context context;
        private final ComponentName component;
        private final MediaSessionManager manager;
        private final Handler main = new Handler(Looper.getMainLooper());
        private final Map<MediaSession.Token, AndroidSession> controllers = new HashMap<>();
        // Worker resolves only a currently subscribed session with an unchanged opaque art ID.
        private volatile Map<String, AndroidSession> byId = Collections.emptyMap();
        private boolean watching, authorizedOnce;
        private long watchGeneration;

        public AndroidBackend(Context context) {
            this.context = context.getApplicationContext();
            component = new ComponentName(this.context, MediaAccessService.class);
            manager = (MediaSessionManager) this.context.getSystemService(Context.MEDIA_SESSION_SERVICE);
        }

        /** Builds an OS intent only. Coordinator chooses an explicit native TV/phone opt-in entry. */
        public Intent consentIntent() {
            Intent intent = new Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            return intent.resolveActivity(context.getPackageManager()) == null ? null : intent;
        }

        @Override public MediaSnapshot.Access access() {
            try {
                ServiceInfo service = context.getPackageManager().getServiceInfo(component, 0);
                if (!service.enabled || manager == null || consentIntent() == null)
                    return MediaSnapshot.Access.UNAVAILABLE;
                boolean granted;
                if (Build.VERSION.SDK_INT >= 27) {
                    NotificationManager notifications = (NotificationManager) context.getSystemService(Context.NOTIFICATION_SERVICE);
                    granted = notifications != null && notifications.isNotificationListenerAccessGranted(component);
                } else {
                    // Supported API 26 grant read only; never mutate secure settings or permissions.
                    granted = false;
                    String enabled = Settings.Secure.getString(context.getContentResolver(), "enabled_notification_listeners");
                    if (enabled != null) for (String name : enabled.split(":")) {
                        if (component.equals(ComponentName.unflattenFromString(name))) { granted = true; break; }
                    }
                }
                if (!granted) return authorizedOnce ? MediaSnapshot.Access.REVOKED : MediaSnapshot.Access.UNAVAILABLE;
                authorizedOnce = true;
                return MediaAccessService.connected() ? MediaSnapshot.Access.AVAILABLE : MediaSnapshot.Access.UNAVAILABLE;
            } catch (PackageManager.NameNotFoundException | RuntimeException unavailable) {
                return MediaSnapshot.Access.UNAVAILABLE;
            }
        }

        @Override public Runnable watchAccess(Runnable changed) {
            ContentObserver observer = new ContentObserver(main) {
                @Override public void onChange(boolean selfChange) { changed.run(); }
            };
            context.getContentResolver().registerContentObserver(
                    Settings.Secure.getUriFor("enabled_notification_listeners"), false, observer);
            Runnable serviceStop;
            try { serviceStop = MediaAccessService.subscribe(changed); }
            catch (RuntimeException failure) { context.getContentResolver().unregisterContentObserver(observer); throw failure; }
            return new Runnable() {
                boolean active = true;
                public void run() {
                    if (!active) return; active = false; serviceStop.run();
                    context.getContentResolver().unregisterContentObserver(observer);
                }
            };
        }

        @Override public Runnable watchSessions(Consumer<List<Session>> changed) {
            if (watching) throw new IllegalStateException("Media backend already observed");
            if (access() != MediaSnapshot.Access.AVAILABLE) throw new SecurityException("Media access unavailable");
            watching = true; long generation = ++watchGeneration;
            MediaSessionManager.OnActiveSessionsChangedListener listener = list -> {
                if (watching && generation == watchGeneration) changed.accept(updateControllers(list));
            };
            try {
                manager.addOnActiveSessionsChangedListener(listener, component, main);
                changed.accept(updateControllers(manager.getActiveSessions(component)));
            } catch (RuntimeException failure) {
                watching = false; watchGeneration++;
                try { manager.removeOnActiveSessionsChangedListener(listener); } catch (RuntimeException ignored) { }
                releaseControllers(); throw failure;
            }
            return new Runnable() {
                boolean active = true;
                public void run() {
                    if (!active) return; active = false; watching = false; watchGeneration++;
                    try { manager.removeOnActiveSessionsChangedListener(listener); }
                    finally { releaseControllers(); }
                }
            };
        }

        private List<Session> updateControllers(List<MediaController> list) {
            Map<MediaSession.Token, AndroidSession> next = new HashMap<>();
            if (list != null) for (MediaController controller : list) {
                MediaSession.Token token = controller.getSessionToken();
                AndroidSession session = controllers.get(token);
                if (session == null) session = new AndroidSession(controller, main);
                next.put(token, session);
            }
            for (Map.Entry<MediaSession.Token, AndroidSession> old : controllers.entrySet())
                if (!next.containsKey(old.getKey())) old.getValue().close();
            controllers.clear(); controllers.putAll(next);
            Map<String, AndroidSession> ids = new HashMap<>();
            for (AndroidSession session : controllers.values()) ids.put(session.id(), session);
            byId = Collections.unmodifiableMap(ids);
            return new ArrayList<>(controllers.values());
        }

        private void releaseControllers() {
            byId = Collections.emptyMap();
            for (AndroidSession session : controllers.values()) session.close();
            controllers.clear();
        }

        @Override public MediaArtwork.Source resolve(String sessionId, String artworkId) throws IOException {
            AndroidSession session = byId.get(sessionId);
            if (session == null || !session.matches(artworkId)) return null;
            MediaMetadata metadata = session.controller.getMetadata();
            Art art = Art.read(metadata);
            if (!session.matches(artworkId) || !art.sourceIdentity.equals(session.sourceIdentity)) return null;
            if (art.bitmap != null) return MediaArtwork.Source.bitmap(art.bitmap);
            if (art.uri == null) return null;
            if ("https".equalsIgnoreCase(art.uri.getScheme())) {
                // No network/DNS on main. The shared opener validates every hop on the worker.
                MediaArtwork.Source source = MediaArtwork.Source.publicHttps(art.uri.toString());
                return MediaArtwork.Source.stream(() -> {
                    if (!session.matches(artworkId)) throw new IOException("Artwork no longer current");
                    return source.openStream();
                });
            }
            if (!"content".equalsIgnoreCase(art.uri.getScheme()) || art.uri.getAuthority() == null
                    || art.uri.getAuthority().isEmpty() || art.uri.getUserInfo() != null) return null;
            // OS enforces the source provider's read grant; SecurityException is missing art.
            return MediaArtwork.Source.stream(() -> {
                if (!session.matches(artworkId)) throw new IOException("Artwork no longer current");
                return context.getContentResolver().openInputStream(art.uri);
            });
        }
    }

    private static final class AndroidSession implements Session {
        final MediaController controller;
        final Handler handler;
        final String id = UUID.randomUUID().toString();
        volatile MediaSnapshot current;
        volatile String artFingerprint = "", sourceIdentity = "";
        volatile boolean active;
        Runnable changed;
        MediaController.Callback callback;
        AndroidSession(MediaController controller, Handler handler) { this.controller = controller; this.handler = handler; }
        public String id() { return id; }
        public MediaSnapshot snapshot() { return current; }
        boolean matches(String artworkId) {
            MediaSnapshot value = current;
            return active && value != null && value.state != MediaSnapshot.State.STOPPED
                    && !artworkId.isEmpty() && artworkId.equals(value.artworkId);
        }
        public Runnable subscribe(Runnable changed) {
            if (active) throw new IllegalStateException("Controller already observed");
            active = true; this.changed = changed;
            callback = new MediaController.Callback() {
                @Override public void onMetadataChanged(MediaMetadata value) {
                    if (active && callback == this) { metadata(value); notifyChanged(); }
                }
                @Override public void onPlaybackStateChanged(PlaybackState value) {
                    if (active && callback == this && (current == null || state(value) != current.state)) { playback(value); notifyChanged(); }
                }
                @Override public void onSessionDestroyed() {
                    if (!active || callback != this) return;
                    Runnable notify = AndroidSession.this.changed;
                    current = MediaSnapshot.empty(MediaSnapshot.Access.AVAILABLE, System.currentTimeMillis());
                    close(); if (notify != null) notify.run();
                }
            };
            try {
                controller.registerCallback(callback, handler);
                metadata(controller.getMetadata()); playback(controller.getPlaybackState());
            } catch (RuntimeException failure) { close(); throw failure; }
            return this::close;
        }
        private void metadata(MediaMetadata metadata) {
            Art art = Art.read(metadata);
            String artworkId = current == null ? "" : current.artworkId;
            if (!art.fingerprint.equals(artFingerprint) || artworkId.isEmpty())
                artworkId = art.present() ? UUID.randomUUID().toString() : "";
            artFingerprint = art.fingerprint; sourceIdentity = art.sourceIdentity;
            MediaSnapshot.State state = current == null ? MediaSnapshot.State.PAUSED : current.state;
            current = new MediaSnapshot(0, id, controller.getPackageName(), text(metadata, MediaMetadata.METADATA_KEY_TITLE),
                    text(metadata, MediaMetadata.METADATA_KEY_ARTIST), artworkId, state,
                    MediaSnapshot.Access.AVAILABLE, System.currentTimeMillis());
        }
        private void playback(PlaybackState value) {
            MediaSnapshot previous = current;
            MediaSnapshot.State state = state(value);
            // STOPPED constructor clears metadata; on resume reacquire source metadata once.
            if (previous == null || (previous.state == MediaSnapshot.State.STOPPED && state != previous.state)) {
                current = null; metadata(controller.getMetadata()); previous = current;
            }
            current = new MediaSnapshot(0, id, controller.getPackageName(), previous.title, previous.artist,
                    previous.artworkId, state, MediaSnapshot.Access.AVAILABLE, System.currentTimeMillis());
            if (state == MediaSnapshot.State.STOPPED) { artFingerprint = ""; sourceIdentity = ""; }
        }
        private void notifyChanged() { if (changed != null) changed.run(); }
        void close() {
            active = false; changed = null;
            MediaController.Callback previous = callback; callback = null;
            current = null; artFingerprint = ""; sourceIdentity = "";
            if (previous != null) try { controller.unregisterCallback(previous); } catch (RuntimeException ignored) { }
        }
        private static MediaSnapshot.State state(PlaybackState value) {
            if (value == null) return MediaSnapshot.State.STOPPED;
            switch (value.getState()) {
                case PlaybackState.STATE_PLAYING:
                case PlaybackState.STATE_BUFFERING:
                case PlaybackState.STATE_CONNECTING:
                case PlaybackState.STATE_FAST_FORWARDING:
                case PlaybackState.STATE_REWINDING: return MediaSnapshot.State.PLAYING;
                case PlaybackState.STATE_PAUSED: return MediaSnapshot.State.PAUSED;
                default: return MediaSnapshot.State.STOPPED;
            }
        }
    }

    /** Source values remain local and transient; none enter MediaSnapshot or logs. */
    private static final class Art {
        final Bitmap bitmap; final Uri uri; final String fingerprint, sourceIdentity;
        Art(Bitmap bitmap, Uri uri, String sourceIdentity, String fingerprint) {
            this.bitmap = bitmap; this.uri = uri; this.sourceIdentity = sourceIdentity; this.fingerprint = fingerprint;
        }
        boolean present() { return bitmap != null || uri != null; }
        static Art read(MediaMetadata metadata) {
            if (metadata == null) return new Art(null, null, "", "");
            Bitmap bitmap = null;
            for (String key : new String[]{MediaMetadata.METADATA_KEY_ART, MediaMetadata.METADATA_KEY_ALBUM_ART,
                    MediaMetadata.METADATA_KEY_DISPLAY_ICON}) {
                bitmap = metadata.getBitmap(key); if (bitmap != null && !bitmap.isRecycled()) break; bitmap = null;
            }
            Uri uri = null, publicHttps = null;
            if (bitmap == null) for (String key : new String[]{MediaMetadata.METADATA_KEY_ART_URI,
                    MediaMetadata.METADATA_KEY_ALBUM_ART_URI, MediaMetadata.METADATA_KEY_DISPLAY_ICON_URI}) {
                String source = metadata.getString(key);
                if (source == null || source.isEmpty()) continue;
                Uri candidate = Uri.parse(source);
                if ("content".equalsIgnoreCase(candidate.getScheme())) { uri = candidate; break; }
                if (publicHttps == null && "https".equalsIgnoreCase(candidate.getScheme())) publicHttps = candidate;
            }
            if (uri == null) uri = publicHttps;
            if (bitmap == null && uri == null) return new Art(null, null, "", "");
            // Metadata-only fingerprint: no pixel reads, decode or palette work in UI callbacks.
            String track = text(metadata, MediaMetadata.METADATA_KEY_MEDIA_ID) + '\u0000'
                    + text(metadata, MediaMetadata.METADATA_KEY_TITLE) + '\u0000'
                    + text(metadata, MediaMetadata.METADATA_KEY_ARTIST) + '\u0000'
                    + text(metadata, MediaMetadata.METADATA_KEY_ALBUM);
            String source = bitmap != null ? "bitmap:" + bitmap.getWidth() + ":" + bitmap.getHeight() : uri.toString();
            String identity = track + '\u0000' + source;
            // Binder can re-parcel the same image with a different Bitmap generation ID on
            // getMetadata(). Compare stable source/track identity when resolving; generation
            // IDs distinguish callback updates only, never independent parcel instances.
            String fingerprint = identity + (bitmap == null ? "" : ":" + bitmap.getGenerationId());
            return new Art(bitmap, uri, identity, fingerprint);
        }
    }
    private static String text(MediaMetadata value, String key) {
        CharSequence text = value == null ? null : value.getText(key);
        return text == null ? "" : text.toString();
    }
}
