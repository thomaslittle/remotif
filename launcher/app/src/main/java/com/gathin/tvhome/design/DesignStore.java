package com.gathin.tvhome.design;

import android.content.Context;
import android.database.ContentObserver;
import android.os.Handler;
import android.provider.Settings;
import android.util.Log;

import com.gathin.tvhome.core.doc.DocumentLoader;
import com.gathin.tvhome.core.doc.ThemeDocument;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.nio.ByteBuffer;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.Objects;
import java.util.TreeMap;
import java.util.UUID;

/**
 * The active design (docs/designs.md "Transport"): a generation-scoped chunked settings store.
 *
 * <p>Compact UTF-8 JSON is split into lowercase-hex chunks under
 * {@code remotif_design.<generation>.<n>} (at most {@link #CHUNK_HEX_CHARS} characters each);
 * {@code remotif_design.meta} is written last and holds the version, generation, chunk count, byte
 * length and SHA-256. Readers reassemble from the manifest and verify the hash. A missing, partial
 * or mismatched manifest is never treated as a partial design. While the document fits
 * {@link #LEGACY_MAX_JSON_BYTES} the whole hex value is also mirrored to the legacy
 * {@code remotif_design} key, so older launchers still read it.
 *
 * <p>There is no total-document byte cap. Only each settings write argument (one chunk) and each
 * per-asset design rule are bounded; an actual allocation or storage failure is reported.
 *
 * <p>The decode, assembly and settings-map steps are plain Java and are tested on the JVM.
 */
public final class DesignStore {
    private static final String TAG = "DesignStore";

    public static final String SETTING = "remotif_design";
    public static final String MANIFEST_KEY = SETTING + ".meta";
    public static final String PENDING_KEY = SETTING + ".pending";
    /** Largest document still mirrored in the legacy single setting. */
    public static final int LEGACY_MAX_JSON_BYTES = 49_152;
    public static final int CHUNK_HEX_CHARS = 24_576;
    public static final int CHUNK_BYTES = CHUNK_HEX_CHARS / 2;
    public static final int STORE_VERSION = 1;

    /** One-entry cache: Home re-reads the settings on every resume. */
    private static String cachedRaw;
    private static ThemeDocument cachedDoc;

    private DesignStore() {}

    /** The per-document fingerprint used for revision/Undo checks. */
    public static String fingerprint(String json) {
        return json == null ? null : hashHex(json.getBytes(StandardCharsets.UTF_8));
    }

    /** The active document fingerprint, or null for the classic Home/corrupt store. */
    public static String currentFingerprint(Context context) {
        try {
            String json = readJson(context, SETTING);
            return json == null ? null : fingerprint(json);
        } catch (RuntimeException | OutOfMemoryError e) {
            return null;
        }
    }

    // ---- pure decode --------------------------------------------------------------------------

    /** The JSON text of a stored legacy value, or null when it is absent or not hex/UTF-8. */
    public static String json(String stored) {
        if (stored == null) return null;
        String hex = stored.trim();
        if (hex.isEmpty() || hex.equals("null") || (hex.length() & 1) == 1) {
            return null;
        }
        byte[] bytes = unhex(hex);
        if (bytes == null) return null;
        try {
            return StandardCharsets.UTF_8.newDecoder()
                    .onMalformedInput(CodingErrorAction.REPORT)
                    .onUnmappableCharacter(CodingErrorAction.REPORT)
                    .decode(ByteBuffer.wrap(bytes)).toString();
        } catch (CharacterCodingException e) {
            return null;
        }
    }

    /**
     * Reassemble a document from a settings map ({@code remotif_design}, {@code remotif_design.meta}
     * and generation chunk keys). A manifest that is present but partial, malformed or
     * hash-mismatched throws {@link IllegalArgumentException}; it never returns a prefix. With no
     * manifest the legacy single value is decoded, or null when absent/invalid.
     */
    public static String json(Map<String, String> settings) {
        return json(settings, SETTING);
    }

    /** As {@link #json(Map)}, for the active store or a saved-design base key. */
    public static String json(Map<String, String> settings, String base) {
        String legacy = settings.get(base);
        String meta = settings.get(base + ".meta");
        if (meta == null) return json(legacy);
        Manifest manifest = manifest(meta);
        String generation = manifest.generation;
        if (generation != null) {
            if (generation.isEmpty() || generation.length() > 96 || !safeId(generation)) {
                throw new IllegalArgumentException("The chunked design generation is invalid.");
            }
        }
        try {
            StringBuilder hex = new StringBuilder();
            for (int i = 0; i < manifest.chunks; i++) {
                String key = generation == null ? base + "." + i : base + "." + generation + "." + i;
                String chunk = settings.get(key);
                if (chunk == null) {
                    throw new IllegalArgumentException(
                            "The chunked design is incomplete: chunk " + i + " is missing.");
                }
                if (chunk.length() > CHUNK_HEX_CHARS || !lowerHex(chunk)) {
                    throw new IllegalArgumentException("The chunked design chunk " + i + " is malformed.");
                }
                hex.append(chunk);
            }
            if (hex.length() != manifest.bytes * 2) {
                throw new IllegalArgumentException("The chunked design does not match its manifest length.");
            }
            byte[] raw = unhex(hex.toString());
            if (raw == null || raw.length != manifest.bytes) {
                throw new IllegalArgumentException("The chunked design cannot be decoded.");
            }
            if (!manifest.sha256.equals(hashHex(raw))) {
                throw new IllegalArgumentException("The chunked design failed its SHA-256 check.");
            }
            return StandardCharsets.UTF_8.newDecoder()
                    .onMalformedInput(CodingErrorAction.REPORT)
                    .onUnmappableCharacter(CodingErrorAction.REPORT)
                    .decode(ByteBuffer.wrap(raw)).toString();
        } catch (CharacterCodingException e) {
            throw new IllegalArgumentException("The chunked design is not UTF-8.", e);
        } catch (OutOfMemoryError e) {
            throw new IllegalArgumentException("Not enough memory to read the design.", e);
        }
    }

    /**
     * A loaded document, or null when it does not load, is not schemaVersion 1 or has no
     * {@code home} surface. There is no total-size rejection.
     */
    private static String lastJson;
    private static ThemeDocument lastDoc;

    /**
     * The same JSON returns the same (immutable) document, so Home can tell an unchanged design by
     * identity on resume and keep its views, shader layer and focus instead of rebuilding them.
     */
    public static synchronized ThemeDocument parse(String json) {
        if (json == null) return null;
        try {
            if (json.equals(lastJson)) return lastDoc;
            ThemeDocument doc = DocumentLoader.load(json);
            if (doc.schemaVersion() != 1 || !doc.surface("home").isPresent()) return null;
            lastJson = json;
            lastDoc = doc;
            return doc;
        } catch (RuntimeException | StackOverflowError | OutOfMemoryError e) {
            return null;
        }
    }

    public static ThemeDocument decode(String stored) {
        return parse(json(stored));
    }

    /** Lowercase hex of the UTF-8 JSON, the inverse of {@link #json(String)}. */
    public static String encode(String json) {
        return hex(json.getBytes(StandardCharsets.UTF_8));
    }

    /**
     * The settings representation for a compact document. A fresh generation id is used; the
     * manifest is written last by {@link #writeSettings}.
     */
    public static Map<String, String> settingsFor(String json) {
        return settingsFor(json, SETTING);
    }

    /** The settings representation for a compact document and one store base key. */
    public static Map<String, String> settingsFor(String json, String base) {
        return settingsFor(json, base, newGeneration(), null);
    }

    private static Map<String, String> settingsFor(
            String json, String base, String generation, Manifest previous) {
        byte[] bytes = json.getBytes(StandardCharsets.UTF_8);
        Map<String, String> values = new TreeMap<>();
        int chunks = (bytes.length + CHUNK_BYTES - 1) / CHUNK_BYTES;
        for (int i = 0; i < chunks; i++) {
            int from = i * CHUNK_BYTES;
            int to = Math.min(bytes.length, from + CHUNK_BYTES);
            values.put(base + "." + generation + "." + i,
                    hex(java.util.Arrays.copyOfRange(bytes, from, to)));
        }
        if (bytes.length <= LEGACY_MAX_JSON_BYTES) values.put(base, hex(bytes));
        values.put(base + ".meta", manifestJson(chunks, bytes.length, hashHex(bytes), generation, previous));
        return values;
    }

    /**
     * Remove one generation's chunks. Used after the manifest switches or when an abandoned
     * generation is cleaned up.
     */
    public static void deleteGeneration(Context context, String base, String generation, int chunks) {
        android.content.ContentResolver resolver = context.getContentResolver();
        if (generation == null) {
            for (int i = 0; i < chunks; i++) put(resolver, base + "." + i, null);
        } else {
            for (int i = 0; i < chunks; i++) put(resolver, base + "." + generation + "." + i, null);
        }
    }

    /**
     * The document with a {@code screensaver} surface: its own, or (contract "Screensaver") the
     * home background with a single centred clock in the design's largest typeface.
     */
    public static ThemeDocument withScreensaver(ThemeDocument doc) {
        if (doc.surface("screensaver").isPresent()) return doc;
        try {
            JsonObject root = JsonParser.parseString(doc.toJson()).getAsJsonObject();
            JsonObject surfaces = root.getAsJsonObject("surfaces");
            JsonObject home = surfaces.getAsJsonObject("home");
            JsonObject screensaver = new JsonObject();
            if (home.has("background")) screensaver.add("background", home.get("background").deepCopy());
            JsonObject clock = new JsonObject();
            clock.addProperty("id", "fallback-clock");
            clock.addProperty("type", "clock");
            JsonObject rect = new JsonObject();
            rect.addProperty("x", 360);
            rect.addProperty("y", 360);
            rect.addProperty("w", 1200);
            rect.addProperty("h", 360);
            clock.add("rect", rect);
            clock.add("props", new JsonObject());
            JsonObject style = new JsonObject();
            style.addProperty("font", largestFont(doc));
            style.addProperty("size", 200);
            style.addProperty("align", "center");
            style.addProperty("valign", "center");
            clock.add("style", style);
            JsonArray widgets = new JsonArray();
            widgets.add(clock);
            screensaver.add("widgets", widgets);
            surfaces.add("screensaver", screensaver);
            return DocumentLoader.load(root.toString());
        } catch (RuntimeException e) {
            return doc;
        }
    }

    /** The font token with the largest size: the design's display face. */
    static String largestFont(ThemeDocument doc) {
        String best = "body";
        double bestSize = -1;
        for (Map.Entry<String, com.gathin.tvhome.core.doc.FontSpec> entry : doc.theme().fonts().entrySet()) {
            JsonElement size = entry.getValue().extra().get("size");
            double value = size != null && size.isJsonPrimitive() && size.getAsJsonPrimitive().isNumber()
                    ? size.getAsDouble() : 32;
            if (value > bestSize || (value == bestSize && entry.getKey().compareTo(best) < 0)) {
                best = entry.getKey();
                bestSize = value;
            }
        }
        return best;
    }

    // ---- settings -----------------------------------------------------------------------------

    /** The legacy single-key value, kept for older callers and diagnostics. */
    public static String readRaw(Context context) {
        try {
            return Settings.Global.getString(context.getContentResolver(), SETTING);
        } catch (RuntimeException e) {
            return null;
        }
    }

    /** Every design key for the active store, or for another {@code base} such as a saved design. */
    public static Map<String, String> readSettings(Context context, String base) {
        Map<String, String> values = new LinkedHashMap<>();
        try {
            String legacy = Settings.Global.getString(context.getContentResolver(), base);
            if (legacy != null) values.put(base, legacy);
            String meta = Settings.Global.getString(context.getContentResolver(), base + ".meta");
            if (meta != null) {
                values.put(base + ".meta", meta);
                Manifest manifest = manifest(meta);
                for (int i = 0; i < manifest.chunks; i++) {
                    String key = manifest.generation == null
                            ? base + "." + i : base + "." + manifest.generation + "." + i;
                    String chunk = Settings.Global.getString(context.getContentResolver(), key);
                    if (chunk != null) values.put(key, chunk);
                }
            }
        } catch (RuntimeException | OutOfMemoryError ignored) {
            // An unreadable settings provider reads as no design; Home keeps the classic layout.
        }
        return values;
    }

    public static Map<String, String> readSettings(Context context) {
        return readSettings(context, SETTING);
    }

    /** Assembled JSON for one store. A corrupt manifest throws; callers that render catch it. */
    public static String readJson(Context context, String base) {
        return json(readSettings(context, base), base);
    }

    /** The active design, or null for the native Home. Never throws. */
    public static synchronized ThemeDocument read(Context context) {
        String json;
        try {
            json = readJson(context, SETTING);
        } catch (RuntimeException e) {
            Log.w(TAG, "ignoring an incomplete or corrupt chunked design: " + e.getMessage());
            return null;
        }
        if (json == null || json.trim().isEmpty()) return null;
        if (json.equals(cachedRaw)) return cachedDoc;
        ThemeDocument doc = parse(json);
        if (doc == null) Log.w(TAG, "ignoring an invalid remotif_design (" + json.length() + " chars)");
        cachedRaw = json;
        cachedDoc = doc;
        return doc;
    }

    /**
     * Write one design store atomically:
     * 1. delete any abandoned pending generation and any retired previous generation;
     * 2. write a pending marker and the new generation's chunks;
     * 3. re-read and hash-verify the new generation before the manifest is published;
     * 4. update the legacy mirror, publish the manifest last;
     * 5. delete the previous generation and the pending marker, then verify.
     */
    public static void writeSettings(Context context, String base, String json) {
        android.content.ContentResolver resolver = context.getContentResolver();
        Manifest old = readManifest(context, base);
        Pending pending = readPending(context, base);
        if (pending != null && (old == null || !Objects.equals(old.generation, pending.generation))) {
            deleteGeneration(context, base, pending.generation, pending.chunks);
        }
        put(resolver, base + ".pending", null);
        if (old != null && old.previous != null
                && !Objects.equals(old.generation, old.previous.generation)) {
            deleteGeneration(context, base, old.previous.generation, old.previous.chunks);
        }

        String generation = newGeneration();
        Map<String, String> target = settingsFor(json, base, generation, old);
        Pending marker = new Pending();
        marker.generation = generation;
        marker.chunks = (json.getBytes(StandardCharsets.UTF_8).length + CHUNK_BYTES - 1) / CHUNK_BYTES;
        JsonObject pendingJson = new JsonObject();
        pendingJson.addProperty("generation", marker.generation);
        pendingJson.addProperty("chunks", marker.chunks);
        put(resolver, base + ".pending", pendingJson.toString());
        try {
            for (Map.Entry<String, String> entry : target.entrySet()) {
                if (entry.getKey().startsWith(base + "." + generation + ".")) {
                    put(resolver, entry.getKey(), entry.getValue());
                }
            }
            Manifest staged = manifest(target.get(base + ".meta"));
            String verified = readGeneration(context, base, staged);
            if (!json.equals(verified)) {
                throw new IllegalStateException(
                        "The TV did not keep the new design generation exactly. The previous design is still active.");
            }
        } catch (RuntimeException e) {
            try {
                deleteGeneration(context, base, generation, marker.chunks);
                put(resolver, base + ".pending", null);
            } catch (RuntimeException ignored) {
            }
            throw e;
        }

        put(resolver, base, target.get(base));
        put(resolver, base + ".meta", target.get(base + ".meta"));
        put(resolver, base + ".pending", null);
        if (old != null) deleteGeneration(context, base, old.generation, old.chunks);
        if (old != null && old.previous != null) {
            deleteGeneration(context, base, old.previous.generation, old.previous.chunks);
        }
        String assembled = readJson(context, base);
        if (!json.equals(assembled)) {
            throw new IllegalStateException("The TV did not keep the chunked design exactly.");
        }
    }

    public static void write(Context context, String json) {
        writeSettings(context, SETTING, json);
    }

    /** Remove the design store, including every generation and the pending marker. */
    public static void deleteSettings(Context context, String base) {
        android.content.ContentResolver resolver = context.getContentResolver();
        Manifest old = readManifest(context, base);
        Pending pending = readPending(context, base);
        put(resolver, base + ".meta", null);
        put(resolver, base, null);
        put(resolver, base + ".pending", null);
        if (old != null) {
            deleteGeneration(context, base, old.generation, old.chunks);
            if (old.previous != null) {
                deleteGeneration(context, base, old.previous.generation, old.previous.chunks);
            }
        }
        if (pending != null) deleteGeneration(context, base, pending.generation, pending.chunks);
    }

    public static void delete(Context context) {
        deleteSettings(context, SETTING);
    }

    /** Calls {@code onChange} on {@code handler}'s thread whenever the design switches. */
    public static ContentObserver observe(Context context, Handler handler, Runnable onChange) {
        ContentObserver legacy = new ContentObserver(handler) {
            @Override
            public void onChange(boolean selfChange) {
                onChange.run();
            }
        };
        ContentObserver manifest = new ContentObserver(handler) {
            @Override
            public void onChange(boolean selfChange) {
                onChange.run();
            }
        };
        context.getContentResolver().registerContentObserver(
                Settings.Global.getUriFor(SETTING), false, legacy);
        context.getContentResolver().registerContentObserver(
                Settings.Global.getUriFor(MANIFEST_KEY), false, manifest);
        return new CompositeObserver(handler, legacy, manifest);
    }

    public static void unobserve(Context context, ContentObserver observer) {
        if (observer == null) return;
        if (observer instanceof CompositeObserver composite) {
            for (ContentObserver part : composite.parts) {
                context.getContentResolver().unregisterContentObserver(part);
            }
        } else {
            context.getContentResolver().unregisterContentObserver(observer);
        }
    }

    private static final class CompositeObserver extends ContentObserver {
        final ContentObserver[] parts;

        CompositeObserver(Handler handler, ContentObserver... parts) {
            super(handler);
            this.parts = parts;
        }
    }

    // ---- helpers ------------------------------------------------------------------------------

    private static String readGeneration(Context context, String base, Manifest manifest) {
        StringBuilder hex = new StringBuilder();
        for (int i = 0; i < manifest.chunks; i++) {
            String key = manifest.generation == null
                    ? base + "." + i : base + "." + manifest.generation + "." + i;
            String chunk = Settings.Global.getString(context.getContentResolver(), key);
            if (chunk == null) {
                throw new IllegalArgumentException(
                        "The chunked design is incomplete: chunk " + i + " is missing.");
            }
            if (chunk.length() > CHUNK_HEX_CHARS || !lowerHex(chunk)) {
                throw new IllegalArgumentException("The chunked design chunk " + i + " is malformed.");
            }
            hex.append(chunk);
        }
        byte[] raw = unhex(hex.toString());
        if (raw == null || raw.length != manifest.bytes
                || !manifest.sha256.equals(hashHex(raw))) {
            throw new IllegalArgumentException("The chunked design failed its SHA-256 check.");
        }
        try {
            return StandardCharsets.UTF_8.newDecoder()
                    .onMalformedInput(CodingErrorAction.REPORT)
                    .onUnmappableCharacter(CodingErrorAction.REPORT)
                    .decode(ByteBuffer.wrap(raw)).toString();
        } catch (CharacterCodingException e) {
            throw new IllegalArgumentException("The chunked design is not UTF-8.", e);
        }
    }

    private static Manifest readManifest(Context context, String base) {
        try {
            String meta = Settings.Global.getString(context.getContentResolver(), base + ".meta");
            return meta == null ? null : manifest(meta);
        } catch (RuntimeException e) {
            return null;
        }
    }

    private static Pending readPending(Context context, String base) {
        try {
            String text = Settings.Global.getString(context.getContentResolver(), base + ".pending");
            if (text == null) return null;
            JsonObject value = JsonParser.parseString(text).getAsJsonObject();
            Pending pending = new Pending();
            pending.generation = stringField(value, "generation");
            pending.chunks = intField(value, "chunks");
            return pending;
        } catch (RuntimeException e) {
            return null;
        }
    }

    private static Manifest manifest(String text) {
        JsonObject value;
        try {
            JsonElement parsed = JsonParser.parseString(text);
            if (!parsed.isJsonObject()) throw new IllegalArgumentException("not an object");
            value = parsed.getAsJsonObject();
        } catch (RuntimeException e) {
            throw new IllegalArgumentException("The chunked design manifest is invalid.", e);
        }
        Manifest manifest = new Manifest();
        manifest.version = intField(value, "version");
        JsonElement generation = value.get("generation");
        manifest.generation = generation == null || generation.isJsonNull()
                ? null : stringField(value, "generation");
        manifest.chunks = intField(value, "chunks");
        manifest.bytes = longField(value, "bytes");
        manifest.sha256 = stringField(value, "sha256");
        if (manifest.version != STORE_VERSION) {
            throw new IllegalArgumentException("The chunked design manifest uses an unsupported version.");
        }
        if (manifest.chunks < 0 || manifest.bytes < 0
                || manifest.chunks != (manifest.bytes + CHUNK_BYTES - 1) / CHUNK_BYTES) {
            throw new IllegalArgumentException(
                    "The chunked design manifest does not match its byte length.");
        }
        if (manifest.sha256.length() != 64 || !lowerHex(manifest.sha256)) {
            throw new IllegalArgumentException("The chunked design manifest has an invalid hash.");
        }
        if (manifest.generation != null
                && (manifest.generation.isEmpty() || manifest.generation.length() > 96
                || !safeId(manifest.generation))) {
            throw new IllegalArgumentException("The chunked design generation is invalid.");
        }
        JsonElement previous = value.get("previous");
        if (previous != null && previous.isJsonObject()) {
            JsonObject p = previous.getAsJsonObject();
            manifest.previous = new Manifest.Previous();
            JsonElement g = p.get("generation");
            manifest.previous.generation = g == null || g.isJsonNull()
                    ? null : stringField(p, "generation");
            manifest.previous.chunks = intField(p, "chunks");
            manifest.previous.layout = stringField(p, "layout");
        }
        return manifest;
    }

    private static String manifestJson(
            int chunks, long bytes, String sha256, String generation, Manifest previous) {
        JsonObject value = new JsonObject();
        value.addProperty("version", STORE_VERSION);
        value.addProperty("generation", generation);
        value.addProperty("chunks", chunks);
        value.addProperty("bytes", bytes);
        value.addProperty("sha256", sha256);
        if (previous != null) {
            JsonObject p = new JsonObject();
            if (previous.generation != null) p.addProperty("generation", previous.generation);
            p.addProperty("chunks", previous.chunks);
            p.addProperty("layout", previous.generation == null ? "numbered" : "generation");
            value.add("previous", p);
        }
        return value.toString();
    }

    private static final class Manifest {
        int version;
        String generation;
        int chunks;
        long bytes;
        String sha256;
        Previous previous;

        static final class Previous {
            String generation;
            int chunks;
            String layout;
        }
    }

    private static final class Pending {
        String generation;
        int chunks;
    }

    private static int intField(JsonObject object, String name) {
        long value = longField(object, name);
        if (value < 0 || value > Integer.MAX_VALUE) {
            throw new IllegalArgumentException("The chunked design manifest has an invalid " + name + ".");
        }
        return (int) value;
    }

    private static long longField(JsonObject object, String name) {
        JsonElement value = object.get(name);
        if (value == null || !value.isJsonPrimitive() || !value.getAsJsonPrimitive().isNumber()) {
            throw new IllegalArgumentException("The chunked design manifest is missing " + name + ".");
        }
        return value.getAsLong();
    }

    private static String stringField(JsonObject object, String name) {
        JsonElement value = object.get(name);
        if (value == null || !value.isJsonPrimitive() || !value.getAsJsonPrimitive().isString()) {
            throw new IllegalArgumentException("The chunked design manifest is missing " + name + ".");
        }
        return value.getAsString();
    }

    private static String newGeneration() {
        return Long.toHexString(System.currentTimeMillis()) + "-"
                + UUID.randomUUID().toString().replace("-", "");
    }

    private static boolean safeId(String text) {
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (!((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-')) return false;
        }
        return true;
    }

    private static boolean lowerHex(String text) {
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f'))) return false;
        }
        return true;
    }

    private static String hex(byte[] bytes) {
        StringBuilder out = new StringBuilder(bytes.length * 2);
        for (byte b : bytes) {
            out.append(Character.forDigit((b >> 4) & 0xF, 16)).append(Character.forDigit(b & 0xF, 16));
        }
        return out.toString();
    }

    private static byte[] unhex(String text) {
        byte[] bytes;
        try {
            bytes = new byte[text.length() / 2];
        } catch (OutOfMemoryError e) {
            return null;
        }
        for (int i = 0; i < bytes.length; i++) {
            int hi = Character.digit(text.charAt(2 * i), 16);
            int lo = Character.digit(text.charAt(2 * i + 1), 16);
            if (hi < 0 || lo < 0) return null;
            bytes[i] = (byte) ((hi << 4) | lo);
        }
        return bytes;
    }

    private static String hashHex(byte[] bytes) {
        return hex(sha256().digest(bytes));
    }

    private static MessageDigest sha256() {
        try {
            return MessageDigest.getInstance("SHA-256");
        } catch (java.security.NoSuchAlgorithmException e) {
            throw new IllegalStateException("SHA-256 is unavailable", e);
        }
    }

    private static void put(android.content.ContentResolver resolver, String key, String value) {
        Settings.Global.putString(resolver, key, value);
    }
}
