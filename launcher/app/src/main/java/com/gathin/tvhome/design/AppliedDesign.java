package com.gathin.tvhome.design;

import android.Manifest;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.util.Log;

import com.gathin.tvhome.core.doc.ThemeDocument;
import com.google.gson.Gson;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.concurrent.CopyOnWriteArrayList;

/**
 * The design the TV is showing, owned by the TV.
 *
 * <p>The desktop writes the chunked {@code Settings.Global} design store over ADB and the launcher
 * renders it. The phone companion has no ADB, so this store becomes the authority: it keeps the applied
 * document, the revision and the exact Undo target in the launcher's own storage, and renders
 * that document through the same {@link DesignHost}. When the launcher holds
 * {@code WRITE_SECURE_SETTINGS} (granted over ADB at install time) it also mirrors every apply to
 * the design store and {@code screensaver_components}, so the TV behaves exactly as it does for a
 * desktop apply. Without that grant the applied design lives only in this store; the
 * screensaver still uses it because {@code TvHomeDream} reads this store.
 *
 * <p>A change to {@code remotif_design} made by anything else (the desktop, a script) is observed
 * on every read: the store adopts it, increments the revision and reports
 * {@code source: "settings"}, and drops Undo because restoring an older document over a newer
 * external one would be a silent overwrite.
 */
public final class AppliedDesign {
    private static final String TAG = "AppliedDesign";
    private static final String PREFS = "remotif_companion";
    private static final String KEY = "design_state";
    private static final String SCREENSAVER = "screensaver_components";
    private static final Gson GSON = new Gson();
    private static final Object LOCK = new Object();
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final CopyOnWriteArrayList<Listener> LISTENERS = new CopyOnWriteArrayList<>();

    private static State cached;
    private static Context appContext;

    private AppliedDesign() {}

    public interface Listener {
        void onAppliedDesignChanged();
    }

    /** A persisted conflict or change report for the phone. */
    public static final class Change {
        public String kind;
        public long atMs;

        Change() {}

        Change(String kind) {
            this.kind = kind;
            this.atMs = System.currentTimeMillis();
        }
    }

    /** The exact state to restore: document, settings value and screensaver component. */
    public static final class Undo {
        public String applied;
        public String screensaver;
        public int revision;
        public String source;
        public long atMs;
    }

    public static final class Draft {
        public String document;
        public int revision;
        public long atMs;
        public String baseRevision;
    }

    /**
     * A write that has been durably announced but not yet committed. It makes an apply that is
     * killed between the Settings.Global write and the state save recoverable: on the next read
     * the TV sees its own target value, finishes the apply and keeps the exact Undo instead of
     * treating the half-written apply as an external change and dropping Undo.
     */
    public static final class Pending {
        public String applied;
        public String settings;
        public Undo undo;
        public int revision;
        public long atMs;
    }

    /** Everything persisted. Field names are the wire names; keep them stable. */
    public static final class State {
        public int revision;
        public boolean initialized;
        public String applied;
        public String appliedSource;
        public String appliedPath;
        public String settingsSeen;
        public boolean settingsInvalid;
        public Undo undo;
        public Draft draft;
        public Pending pending;
        public Change lastChange;
        public long updatedAtMs;
    }

    public static final class Result {
        public int revision;
        public String applied;
        public String path;
        public String source;
        public boolean verified;
        public boolean exact;
        public JsonObject design;
    }

    public static final class ConflictException extends Exception {
        public final int currentRevision;
        public final JsonObject active;

        ConflictException(String message, int currentRevision, JsonObject active) {
            super(message);
            this.currentRevision = currentRevision;
            this.active = active;
        }
    }

    // ---- read -----------------------------------------------------------------------------------

    /** The applied document rendered by Home and the screensaver, or null for the classic Home. */
    public static ThemeDocument resolve(Context context) {
        State state = state(context);
        if (state.applied == null) return null;
        return DesignStore.parse(state.applied);
    }

    public static String appliedJson(Context context) {
        return state(context).applied;
    }

    /** Syncs with {@code remotif_design} and returns a defensive copy. */
    public static State state(Context context) {
        Context ctx = app(context);
        synchronized (LOCK) {
            State state = sync(ctx);
            return GSON.fromJson(GSON.toJson(state), State.class);
        }
    }

    /** IDs and names of the applied document, `{}` when there is none. */
    public static JsonObject meta(String json) {
        JsonObject meta = new JsonObject();
        if (json == null) return meta;
        try {
            JsonElement parsed = JsonParser.parseString(json);
            if (!parsed.isJsonObject()) return meta;
            JsonElement raw = parsed.getAsJsonObject().get("meta");
            if (raw != null && raw.isJsonObject()) return raw.getAsJsonObject();
        } catch (RuntimeException ignored) {
        }
        return meta;
    }

    public static boolean canWriteSettings(Context context) {
        return context.checkSelfPermission(Manifest.permission.WRITE_SECURE_SETTINGS)
                == PackageManager.PERMISSION_GRANTED;
    }

    public static void addListener(Listener listener) {
        if (listener != null) LISTENERS.addIfAbsent(listener);
    }

    public static void removeListener(Listener listener) {
        LISTENERS.remove(listener);
    }

    /** Re-reads settings; for the ContentObserver. */
    public static void refresh(Context context) {
        state(context);
    }

    // ---- write ----------------------------------------------------------------------------------

    /** Applies a validated document. {@code baseRevision} null means "whatever is current". */
    public static Result apply(Context context, String json, Integer baseRevision) throws ConflictException {
        String compact = compact(json);
        if (compact == null) throw new IllegalArgumentException("That design is not valid for this launcher.");
        Context ctx = app(context);
        synchronized (LOCK) {
            State state = sync(ctx);
            checkRevision(state, baseRevision);
            String fingerprint = DesignStore.fingerprint(compact);
            Undo undo = new Undo();
            undo.applied = state.applied;
            undo.screensaver = readScreensaver(ctx);
            undo.revision = state.revision;
            undo.source = state.appliedSource;
            undo.atMs = System.currentTimeMillis();

            Pending pending = new Pending();
            pending.applied = compact;
            pending.settings = fingerprint;
            pending.undo = undo;
            pending.revision = state.revision;
            pending.atMs = System.currentTimeMillis();
            // Announce the intent before touching Settings.Global. If the process dies after
            // the settings write, sync() can finish this apply and keep the exact Undo.
            state.pending = pending;
            save(ctx, state);

            boolean wrote = writeSettings(ctx, compact);
            state.undo = undo;
            state.applied = compact;
            state.appliedSource = "companion";
            state.appliedPath = wrote ? "settings" : "app";
            state.settingsInvalid = false;
            state.settingsSeen = DesignStore.currentFingerprint(ctx);
            state.lastChange = new Change("companion-apply");
            state.revision += 1;
            state.updatedAtMs = System.currentTimeMillis();
            save(ctx, state);
            if (wrote) writeScreensaver(ctx, dream(ctx));
            state.pending = null;
            save(ctx, state);

            Result result = new Result();
            result.revision = state.revision;
            result.applied = state.applied;
            result.path = state.appliedPath;
            result.source = state.appliedSource;
            result.design = meta(state.applied);
            result.exact = true;
            result.verified = verifyApplied(ctx, state);
            notifyChanged();
            return result;
        }
    }

    /** Restores the exact design, settings value and screensaver saved by the last apply. */
    public static Result undo(Context context, Integer baseRevision) throws ConflictException {
        Context ctx = app(context);
        synchronized (LOCK) {
            State state = sync(ctx);
            checkRevision(state, baseRevision);
            Undo undo = state.undo;
            if (undo == null) {
                throw new ConflictException("There is no design Undo on this TV. Apply a design first.",
                        state.revision, meta(state.applied));
            }
            if (state.revision != undo.revision + 1) {
                throw new ConflictException(
                        "The TV changed after that apply, so Undo would overwrite a newer design. Nothing was changed.",
                        state.revision, meta(state.applied));
            }
            boolean wrote = writeSettings(ctx, undo.applied);
            writeScreensaver(ctx, undo.screensaver);
            state.applied = undo.applied;
            state.appliedSource = "companion-undo";
            state.appliedPath = wrote ? "settings" : "app";
            state.settingsInvalid = false;
            state.settingsSeen = DesignStore.currentFingerprint(ctx);
            state.undo = null;
            state.lastChange = new Change("companion-undo");
            state.revision += 1;
            state.updatedAtMs = System.currentTimeMillis();
            save(ctx, state);

            Result result = new Result();
            result.revision = state.revision;
            result.applied = state.applied;
            result.path = state.appliedPath;
            result.source = state.appliedSource;
            result.design = meta(state.applied);
            boolean settingsExact = !wrote || Objects.equals(readCanonical(ctx), undo.applied);
            result.exact = Objects.equals(state.applied, undo.applied)
                    && Objects.equals(readScreensaver(ctx), undo.screensaver)
                    && settingsExact;
            result.verified = verifyApplied(ctx, state);
            notifyChanged();
            return result;
        }
    }

    /** Removes the design and shows the classic Home. The previous design stays as Undo. */
    public static Result clear(Context context, Integer baseRevision) throws ConflictException {
        Context ctx = app(context);
        synchronized (LOCK) {
            State state = sync(ctx);
            checkRevision(state, baseRevision);
            Undo undo = new Undo();
            undo.applied = state.applied;
            undo.screensaver = readScreensaver(ctx);
            undo.revision = state.revision;
            undo.source = state.appliedSource;
            undo.atMs = System.currentTimeMillis();

            boolean wrote = writeSettings(ctx, null);
            state.undo = undo;
            state.applied = null;
            state.appliedSource = "companion";
            state.appliedPath = wrote ? "settings" : "app";
            state.settingsSeen = DesignStore.currentFingerprint(ctx);
            state.settingsInvalid = false;
            state.lastChange = new Change("companion-clear");
            state.revision += 1;
            state.updatedAtMs = System.currentTimeMillis();
            save(ctx, state);

            Result result = new Result();
            result.revision = state.revision;
            result.applied = null;
            result.path = state.appliedPath;
            result.source = state.appliedSource;
            result.design = new JsonObject();
            result.exact = true;
            result.verified = verifyApplied(ctx, state);
            notifyChanged();
            return result;
        }
    }

    /** Stores a phone draft on the TV. Never touches what Home is showing. */
    public static Draft saveDraft(Context context, String json, Integer baseRevision) throws ConflictException {
        String compact = compact(json);
        if (compact == null) throw new IllegalArgumentException("That design is not valid for this launcher.");
        Context ctx = app(context);
        synchronized (LOCK) {
            State state = sync(ctx);
            int current = state.draft == null ? 0 : state.draft.revision;
            if (baseRevision != null && baseRevision != current) {
                throw new ConflictException(
                        "The TV draft changed since you opened it. Reload the draft and try again.",
                        state.revision, meta(state.applied));
            }
            Draft draft = new Draft();
            draft.document = compact;
            draft.revision = current + 1;
            draft.atMs = System.currentTimeMillis();
            draft.baseRevision = Integer.toString(state.revision);
            state.draft = draft;
            state.updatedAtMs = System.currentTimeMillis();
            save(ctx, state);
            Draft copy = GSON.fromJson(GSON.toJson(draft), Draft.class);
            notifyChanged();
            return copy;
        }
    }

    public static void deleteDraft(Context context) {
        Context ctx = app(context);
        synchronized (LOCK) {
            State state = sync(ctx);
            state.draft = null;
            state.updatedAtMs = System.currentTimeMillis();
            save(ctx, state);
            notifyChanged();
        }
    }

    // ---- internals ------------------------------------------------------------------------------

    private static State sync(Context ctx) {
        SharedPreferences prefs = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
        if (cached == null) {
            cached = load(prefs);
        }
        State state = cached;
        Map<String, String> settings = DesignStore.readSettings(ctx);
        String applied = canonical(settings);
        String fingerprint = DesignStore.fingerprint(applied);
        boolean present = !settings.isEmpty();
        if (!state.initialized) {
            state.initialized = true;
            state.revision = Math.max(1, state.revision);
            state.applied = applied;
            state.appliedSource = present ? "settings" : "none";
            state.appliedPath = "settings";
            state.settingsSeen = fingerprint;
            state.settingsInvalid = present && applied == null;
            state.updatedAtMs = System.currentTimeMillis();
            save(ctx, state);
            return state;
        }
        if (state.pending != null) {
            Pending pending = state.pending;
            if (pending.settings != null && pending.settings.equals(fingerprint)) {
                // The process died after Settings.Global changed but before the applied state was
                // saved. Finish the same apply and keep its exact Undo.
                state.applied = pending.applied;
                state.appliedSource = "companion";
                state.appliedPath = "settings";
                state.settingsSeen = fingerprint;
                state.settingsInvalid = false;
                state.undo = pending.undo;
                state.revision = pending.revision + 1;
                state.pending = null;
                state.lastChange = new Change("companion-apply-recovered");
                state.updatedAtMs = System.currentTimeMillis();
                save(ctx, state);
                writeScreensaver(ctx, dream(ctx));
                Log.i(TAG, "finished an apply interrupted after Settings.Global wrote the design; "
                        + "revision " + state.revision + " exact Undo kept");
                notifyChanged();
                return state;
            }
            // Settings never changed: the interrupted apply left the previous state untouched.
            state.pending = null;
            state.updatedAtMs = System.currentTimeMillis();
            save(ctx, state);
        }
        if (Objects.equals(fingerprint, state.settingsSeen)) return state;

        // Somebody else changed the design settings: the TV reports it instead of overwriting it.
        state.revision += 1;
        state.applied = applied;
        state.appliedSource = present ? "settings" : "none";
        state.appliedPath = "settings";
        state.settingsInvalid = present && applied == null;
        state.settingsSeen = fingerprint;
        state.undo = null;
        state.lastChange = new Change("external");
        state.updatedAtMs = System.currentTimeMillis();
        save(ctx, state);
        Log.i(TAG, "remotif_design changed outside the companion; revision " + state.revision);
        notifyChanged();
        return state;
    }

    private static State load(SharedPreferences prefs) {
        String raw = prefs.getString(KEY, null);
        if (raw == null) return new State();
        try {
            State state = GSON.fromJson(raw, State.class);
            return state == null ? new State() : state;
        } catch (RuntimeException e) {
            Log.w(TAG, "design state unreadable; starting from the TV's current design", e);
            return new State();
        }
    }

    private static void save(Context ctx, State state) {
        try {
            ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
                    .putString(KEY, GSON.toJson(state)).commit();
        } catch (RuntimeException e) {
            Log.e(TAG, "could not persist the applied design", e);
        }
    }

    private static void checkRevision(State state, Integer baseRevision) throws ConflictException {
        if (baseRevision != null && baseRevision != state.revision) {
            throw new ConflictException(
                    "The TV is at revision " + state.revision + ", not " + baseRevision
                            + ". Reload the current design; nothing was changed.",
                    state.revision, meta(state.applied));
        }
    }

    /** Writes or removes the chunked design. Returns whether Settings actually changed. */
    private static boolean writeSettings(Context ctx, String json) {
        if (!canWriteSettings(ctx)) return false;
        try {
            if (json == null) {
                DesignStore.delete(ctx);
            } else {
                DesignStore.write(ctx, json);
            }
            return true;
        } catch (RuntimeException e) {
            Log.w(TAG, "Settings.Global write refused; the companion render stays authoritative", e);
            return false;
        }
    }

    private static boolean verifyApplied(Context ctx, State state) {
        ThemeDocument doc = state.applied == null ? null : DesignStore.parse(state.applied);
        if (state.applied != null && doc == null) return false;
        if ("settings".equals(state.appliedPath) && canWriteSettings(ctx)) {
            return Objects.equals(DesignStore.currentFingerprint(ctx), state.settingsSeen);
        }
        return true;
    }

    private static String readCanonical(Context ctx) {
        try {
            return DesignStore.readJson(ctx, DesignStore.SETTING);
        } catch (IllegalArgumentException e) {
            return null;
        }
    }

    private static String canonical(Map<String, String> settings) {
        String json;
        try {
            json = DesignStore.json(settings);
        } catch (IllegalArgumentException e) {
            Log.w(TAG, "the chunked design is incomplete or corrupt", e);
            return null;
        }
        ThemeDocument doc = DesignStore.parse(json);
        return doc == null ? null : json;
    }

    private static String compact(String json) {
        if (json == null) return null;
        try {
            ThemeDocument doc = DesignStore.parse(json);
            return doc == null ? null : doc.toJson();
        } catch (RuntimeException e) {
            return null;
        }
    }

    private static String readScreensaver(Context ctx) {
        try {
            return Settings.Secure.getString(ctx.getContentResolver(), SCREENSAVER);
        } catch (RuntimeException e) {
            return null;
        }
    }

    private static void writeScreensaver(Context ctx, String value) {
        if (!canWriteSettings(ctx)) return;
        try {
            Settings.Secure.putString(ctx.getContentResolver(), SCREENSAVER, value);
        } catch (RuntimeException e) {
            Log.w(TAG, "could not restore screensaver_components", e);
        }
    }

    private static String dream(Context ctx) {
        return ctx.getPackageName() + "/com.gathin.tvhome.TvHomeDream";
    }

    private static void notifyChanged() {
        MAIN.post(() -> {
            for (Listener listener : new ArrayList<>(LISTENERS)) {
                try {
                    listener.onAppliedDesignChanged();
                } catch (RuntimeException e) {
                    Log.w(TAG, "design listener failed", e);
                }
            }
        });
    }

    private static Context app(Context context) {
        if (appContext == null || appContext != context.getApplicationContext()) {
            appContext = context.getApplicationContext();
        }
        return appContext;
    }
}
