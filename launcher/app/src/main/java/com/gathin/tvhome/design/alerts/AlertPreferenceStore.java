package com.gathin.tvhome.design.alerts;

import android.content.Context;
import android.provider.Settings;

import com.gathin.tvhome.core.alerts.AlertPreferences;

/**
 * Selected-TV alert preferences in {@code Settings.Global} under one canonical record. Every
 * writer (TV settings, paired clients, MCP review) goes through the same expected-revision check:
 * a stale edit is rejected and the caller re-reads instead of overwriting a newer change.
 * Preferences never grant provider access, MCP disclosure or a visual grant.
 */
public final class AlertPreferenceStore {
    public static final String SETTING = "remotif_alert_options";
    public static final int MAX_BYTES = 32768;

    public record Snapshot(long revision, AlertPreferences preferences) {}

    public interface Result {
        boolean ok();
        Snapshot current();
        String message();
    }

    /** One durable string slot; the Android implementation is {@link Settings.Global}. */
    public interface State {
        String read();
        boolean write(String value);
    }

    private AlertPreferenceStore() {}

    public static Snapshot read(Context context) {
        return read(androidState(context));
    }

    public static Snapshot read(State state) {
        String raw = null;
        try {
            raw = state.read();
        } catch (RuntimeException ignored) { }
        AlertPreferenceEnvelope envelope = AlertPreferenceEnvelope.decode(raw);
        return new Snapshot(envelope.revision, envelope.preferences);
    }

    /** Stale writers get the current value, never last-writer-wins. */
    public static synchronized Result compareAndSet(Context context, long expectedRevision,
                                                    AlertPreferences next) {
        return compareAndSet(androidState(context), expectedRevision, next);
    }

    public static synchronized Result compareAndSet(State state, long expectedRevision,
                                                    AlertPreferences next) {
        Snapshot current = read(state);
        if (current.revision != expectedRevision) {
            return new Result() {
                public boolean ok() { return false; }
                public Snapshot current() { return current; }
                public String message() { return "Notification settings changed elsewhere. Review the refreshed values."; }
            };
        }
        long revision = current.revision + 1;
        String encoded;
        try {
            encoded = AlertPreferenceEnvelope.of(revision, next).encode(revision);
        } catch (RuntimeException invalid) {
            return failure(current, "Notification settings are invalid.");
        }
        if (encoded.length() > MAX_BYTES) {
            return failure(current, "Notification settings are too large.");
        }
        try {
            if (!state.write(encoded)) {
                return failure(current, "The TV did not keep the notification settings.");
            }
        } catch (RuntimeException error) {
            return failure(current, "The TV did not accept the notification settings.");
        }
        Snapshot saved = read(state);
        if (saved.revision != revision || !saved.preferences.toJson().equals(next.toJson())) {
            return failure(saved, "The TV did not keep the notification settings exactly.");
        }
        return new Result() {
            public boolean ok() { return true; }
            public Snapshot current() { return saved; }
            public String message() { return "Notification settings saved."; }
        };
    }

    private static State androidState(Context context) {
        return new State() {
            @Override public String read() {
                return Settings.Global.getString(context.getContentResolver(), SETTING);
            }

            @Override public boolean write(String value) {
                return Settings.Global.putString(context.getContentResolver(), SETTING, value);
            }
        };
    }

    private static Result failure(Snapshot current, String message) {
        return new Result() {
            public boolean ok() { return false; }
            public Snapshot current() { return current; }
            public String message() { return message; }
        };
    }
}
