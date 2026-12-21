package com.gathin.tvhome.design.alerts;

import com.gathin.tvhome.core.alerts.AlertPreferences;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

/** Revisioned envelope around the canonical core preferences. */
public final class AlertPreferenceEnvelope {
    public final long revision;
    public final AlertPreferences preferences;
    private final String canonical;

    private AlertPreferenceEnvelope(long revision, AlertPreferences preferences) {
        this.revision = revision;
        this.preferences = preferences;
        this.canonical = preferences.toJson();
    }

    public static AlertPreferenceEnvelope of(long revision, AlertPreferences preferences) {
        if (preferences == null) throw new IllegalArgumentException("Missing alert preferences");
        if (revision < 0 || revision > 9_007_199_254_740_991L) {
            throw new IllegalArgumentException("Invalid revision");
        }
        return new AlertPreferenceEnvelope(revision, preferences);
    }

    public static AlertPreferenceEnvelope decode(String raw) {
        if (raw == null || raw.length() > 32768) return new AlertPreferenceEnvelope(0, AlertPreferences.parse("{}"));
        try {
            JsonObject object = JsonParser.parseString(raw).getAsJsonObject();
            if (!object.has("revision") || !object.has("preferences")
                    || object.size() != 2) return new AlertPreferenceEnvelope(0, AlertPreferences.parse("{}"));
            long revision = object.get("revision").getAsLong();
            if (revision < 0 || revision > 9_007_199_254_740_991L) throw new IllegalArgumentException();
            AlertPreferences preferences = AlertPreferences.parse(object.get("preferences").toString());
            return new AlertPreferenceEnvelope(revision, preferences);
        } catch (RuntimeException invalid) {
            return new AlertPreferenceEnvelope(0, AlertPreferences.parse("{}"));
        }
    }

    public String encode(long nextRevision) {
        if (nextRevision < 0) throw new IllegalArgumentException("Invalid revision");
        JsonObject object = new JsonObject();
        object.addProperty("revision", nextRevision);
        object.add("preferences", JsonParser.parseString(canonical));
        return object.toString();
    }

    static String canonical(AlertPreferences preferences) {
        return preferences.toJson();
    }
}
