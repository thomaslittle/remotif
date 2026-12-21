package com.gathin.tvhome.companion;

import android.content.Context;
import android.content.SharedPreferences;
import android.util.Base64;

import com.google.gson.Gson;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/**
 * Pairing codes and per-phone tokens for the TV companion.
 *
 * <p>A code is shown on the TV, entered once on the phone, and exchanged for a bearer token. The
 * TV stores only the SHA-256 of each token, so a stolen prefs file cannot be replayed and a token
 * cannot be read back out of the TV. Codes expire after ten minutes or on demand; eight wrong
 * entries lock pairing for a minute. Revoking a token removes it immediately.
 */
public final class CompanionSessions {
    public static final List<String> SCOPES =
            Arrays.asList("design:read", "design:write", "control", "state:read");

    private static final String PREFS = "remotif_companion";
    private static final String KEY_SESSIONS = "sessions";
    private static final String KEY_CODE = "pair_code";
    private static final String KEY_CODE_AT = "pair_code_at";
    private static final String KEY_FAILS = "pair_fails";
    private static final String KEY_FAIL_AT = "pair_fail_at";
    private static final String ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    private static final long CODE_TTL_MS = 10 * 60 * 1000L;
    private static final long LOCK_MS = 60 * 1000L;
    private static final int MAX_FAILS = 8;
    private static final Gson GSON = new Gson();
    private static final SecureRandom RANDOM = new SecureRandom();

    private CompanionSessions() {}

    public static final class Code {
        public final String code;
        public final long expiresAtMs;

        Code(String code, long expiresAtMs) {
            this.code = code;
            this.expiresAtMs = expiresAtMs;
        }
    }

    public static final class Session {
        public String id;
        String hash;
        public String label;
        public long created_at_ms;
        public long last_seen_ms;
        public List<String> scopes = new ArrayList<>();
    }

    public static final class LockedException extends Exception {
        LockedException(String message) {
            super(message);
        }
    }

    private static synchronized SharedPreferences prefs(Context context) {
        return context.getApplicationContext().getSharedPreferences(PREFS, Context.MODE_PRIVATE);
    }

    /** The code to show on the TV; rotates when it has expired. */
    public static synchronized Code currentCode(Context context) {
        SharedPreferences prefs = prefs(context);
        String code = prefs.getString(KEY_CODE, null);
        long at = prefs.getLong(KEY_CODE_AT, 0);
        long now = System.currentTimeMillis();
        if (code == null || code.length() != 6 || now - at > CODE_TTL_MS) {
            code = newCode();
            at = now;
            prefs.edit().putString(KEY_CODE, code).putLong(KEY_CODE_AT, at).commit();
        }
        return new Code(code, at + CODE_TTL_MS);
    }

    public static synchronized String rotate(Context context) {
        String code = newCode();
        long now = System.currentTimeMillis();
        prefs(context).edit().putString(KEY_CODE, code).putLong(KEY_CODE_AT, now)
                .putInt(KEY_FAILS, 0).commit();
        return code;
    }

    private static String newCode() {
        StringBuilder out = new StringBuilder(6);
        for (int i = 0; i < 6; i++) out.append(ALPHABET.charAt(RANDOM.nextInt(ALPHABET.length())));
        return out.toString();
    }

    /** Exchanges a displayed code for a new scoped token. Returns null for a wrong code. */
    public static synchronized String pair(Context context, String input, String label) throws LockedException {
        SharedPreferences prefs = prefs(context);
        long now = System.currentTimeMillis();
        int fails = prefs.getInt(KEY_FAILS, 0);
        long failAt = prefs.getLong(KEY_FAIL_AT, 0);
        if (fails >= MAX_FAILS && now - failAt < LOCK_MS) {
            throw new LockedException("Too many wrong codes. Wait a minute and try again.");
        }
        Code current = currentCode(context);
        String normalized = input == null ? "" : input.replaceAll("[^A-Za-z0-9]", "").toUpperCase();
        if (!current.code.equals(normalized)) {
            prefs.edit().putInt(KEY_FAILS, fails + 1).putLong(KEY_FAIL_AT, now).commit();
            return null;
        }
        prefs.edit().putInt(KEY_FAILS, 0).remove(KEY_FAIL_AT).commit();
        byte[] bytes = new byte[24];
        RANDOM.nextBytes(bytes);
        String token = Base64.encodeToString(bytes, Base64.URL_SAFE | Base64.NO_WRAP | Base64.NO_PADDING);
        Session session = new Session();
        session.id = hex(randomBytes(6));
        session.hash = sha256(token);
        session.label = label == null || label.trim().isEmpty() ? "Phone" : label.trim();
        if (session.label.length() > 40) session.label = session.label.substring(0, 40);
        session.created_at_ms = now;
        session.last_seen_ms = now;
        session.scopes = new ArrayList<>(SCOPES);
        List<Session> all = load(prefs);
        all.add(session);
        save(prefs, all);
        return token;
    }

    /** The session for a bearer token, or null. */
    public static synchronized Session authenticate(Context context, String token) {
        if (token == null || token.length() < 8 || token.length() > 128) return null;
        String hash = sha256(token);
        SharedPreferences prefs = prefs(context);
        List<Session> all = load(prefs);
        for (Session session : all) {
            if (MessageDigest.isEqual(hash.getBytes(StandardCharsets.UTF_8),
                    String.valueOf(session.hash).getBytes(StandardCharsets.UTF_8))) {
                long now = System.currentTimeMillis();
                if (now - session.last_seen_ms > 60_000L) {
                    session.last_seen_ms = now;
                    save(prefs, all);
                }
                return session;
            }
        }
        return null;
    }

    public static synchronized List<Session> list(Context context) {
        return load(prefs(context));
    }

    public static synchronized boolean revoke(Context context, String id) {
        SharedPreferences prefs = prefs(context);
        List<Session> all = load(prefs);
        boolean removed = all.removeIf(session -> session.id.equals(id));
        if (removed) save(prefs, all);
        return removed;
    }

    public static synchronized int revokeAll(Context context) {
        SharedPreferences prefs = prefs(context);
        List<Session> all = load(prefs);
        int count = all.size();
        save(prefs, new ArrayList<>());
        return count;
    }

    public static JsonObject toJson(Session session, boolean current) {
        JsonObject json = new JsonObject();
        json.addProperty("id", session.id);
        json.addProperty("label", session.label);
        json.addProperty("created_at_ms", session.created_at_ms);
        json.addProperty("last_seen_ms", session.last_seen_ms);
        JsonArray scopes = new JsonArray();
        for (String scope : session.scopes) scopes.add(scope);
        json.add("scopes", scopes);
        json.addProperty("current", current);
        return json;
    }

    private static List<Session> load(SharedPreferences prefs) {
        String raw = prefs.getString(KEY_SESSIONS, null);
        if (raw == null || raw.isEmpty()) return new ArrayList<>();
        try {
            JsonElement parsed = JsonParser.parseString(raw);
            if (!parsed.isJsonArray()) return new ArrayList<>();
            List<Session> out = new ArrayList<>();
            for (JsonElement element : parsed.getAsJsonArray()) {
                Session session = GSON.fromJson(element, Session.class);
                if (session != null && session.id != null && session.hash != null) out.add(session);
            }
            return out;
        } catch (RuntimeException e) {
            return new ArrayList<>();
        }
    }

    private static void save(SharedPreferences prefs, List<Session> sessions) {
        JsonArray array = new JsonArray();
        for (Session session : sessions) array.add(GSON.toJsonTree(session));
        prefs.edit().putString(KEY_SESSIONS, array.toString()).commit();
    }

    static String sha256(String value) {
        try {
            MessageDigest digest = MessageDigest.getInstance("SHA-256");
            return hex(digest.digest(value.getBytes(StandardCharsets.UTF_8)));
        } catch (Exception e) {
            throw new IllegalStateException("SHA-256 unavailable", e);
        }
    }

    private static byte[] randomBytes(int count) {
        byte[] bytes = new byte[count];
        RANDOM.nextBytes(bytes);
        return bytes;
    }

    static String hex(byte[] bytes) {
        StringBuilder out = new StringBuilder(bytes.length * 2);
        for (byte b : bytes) {
            out.append(Character.forDigit((b >> 4) & 0xF, 16)).append(Character.forDigit(b & 0xF, 16));
        }
        return out.toString();
    }
}
