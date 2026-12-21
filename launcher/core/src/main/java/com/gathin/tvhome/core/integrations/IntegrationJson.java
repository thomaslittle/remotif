package com.gathin.tvhome.core.integrations;

import com.google.gson.*;
import com.google.gson.stream.*;
import java.io.StringReader;
import java.nio.charset.StandardCharsets;
import java.util.*;

/** Strict boundary for public DTOs. No provider payloads, secrets, executable text or silent coercion. */
public final class IntegrationJson {
    public static final int MAX_BYTES = 32768;
    public static final int MAX_ENTRIES = 50;
    public static final int MAX_DISPLAY_CODE_POINTS = 256;
    // JSON transport carries inert display text; consumers must render it literally, never inject it into HTML.
    // Avoid HTML escaping inflating valid bounded snapshots, matching Rust's JSON serialization.
    private static final Gson GSON = new GsonBuilder().disableHtmlEscaping()
        .setFieldNamingPolicy(FieldNamingPolicy.LOWER_CASE_WITH_UNDERSCORES).create();
    private static final JsonObject SCHEMA = JsonParser.parseString("{\"$schema\":\"https://json-schema.org/draft/2020-12/schema\",\"$id\":\"https://remotif.dev/schema/integrations/v1.json\",\"title\":\"Sanitized integration v1 snapshot\",\"$comment\":\"Wire limit: 32768 UTF-8 bytes, checked by loaders. Times are nonnegative Unix epoch milliseconds. Integers are <= 2^53-1 for Java/Rust/JS parity. Display text is plain inert text, never markup; loaders reject all Unicode Cc/Cf/Cs. Grants are trusted TV store metadata, not caller authority. Missing/null count means unknown, never zero. Each list is bounded at 50 entries. Consent is available on TV or phone, never desktop-only.\",\"$ref\":\"#/$defs/SourceSnapshot\",\"$defs\":{\"Audience\":{\"type\":\"string\",\"enum\":[\"local_widget\",\"mcp\"]},\"SourceId\":{\"type\":\"string\",\"enum\":[\"follower_count\",\"recent_followers\",\"creator_goals\",\"follow_alerts\"]},\"Status\":{\"type\":\"string\",\"enum\":[\"pending\",\"ready\",\"stale\",\"unavailable\",\"reconnect_required\"]},\"RuntimeOwner\":{\"type\":\"string\",\"enum\":[\"tv\",\"desktop\"]},\"AuthMethod\":{\"type\":\"string\",\"enum\":[\"device_code\"]},\"IntegrationError\":{\"type\":\"string\",\"enum\":[\"setup_required\",\"not_authorized\",\"stale_revision\",\"wrong_target\",\"expired\",\"cancelled\",\"reconnect_required\",\"unavailable\",\"invalid_data\"]},\"Follower\":{\"type\":\"object\",\"properties\":{\"user_id\":{\"type\":\"string\",\"pattern\":\"^[A-Za-z0-9_.:-]{1,128}$\"},\"display_name\":{\"type\":\"string\",\"maxLength\":256,\"pattern\":\"^[^\\\\u0000-\\\\u001f\\\\u007f-\\\\u009f\\u00ad\\u0600-\\u0605\\u061c\\u06dd\\u070f\\u0890-\\u0891\\u08e2\\u180e\\u200b-\\u200f\\u202a-\\u202e\\u2060-\\u2064\\u2066-\\u206f\\ufeff\\ufff9-\\ufffb\\ud804\\udcbd\\ud804\\udccd\\ud80d\\udc30-\\ud80d\\udc3f\\ud82f\\udca0-\\ud82f\\udca3\\ud834\\udd73-\\ud834\\udd7a\\udb40\\udc01\\udb40\\udc20-\\udb40\\udc7f]*$\"},\"followed_at\":{\"type\":\"integer\",\"minimum\":0,\"maximum\":9007199254740991}},\"required\":[\"user_id\",\"display_name\",\"followed_at\"],\"additionalProperties\":false},\"Goal\":{\"type\":\"object\",\"properties\":{\"id\":{\"type\":\"string\",\"pattern\":\"^[A-Za-z0-9_.:-]{1,128}$\"},\"description\":{\"type\":\"string\",\"maxLength\":256,\"pattern\":\"^[^\\\\u0000-\\\\u001f\\\\u007f-\\\\u009f\\u00ad\\u0600-\\u0605\\u061c\\u06dd\\u070f\\u0890-\\u0891\\u08e2\\u180e\\u200b-\\u200f\\u202a-\\u202e\\u2060-\\u2064\\u2066-\\u206f\\ufeff\\ufff9-\\ufffb\\ud804\\udcbd\\ud804\\udccd\\ud80d\\udc30-\\ud80d\\udc3f\\ud82f\\udca0-\\ud82f\\udca3\\ud834\\udd73-\\ud834\\udd7a\\udb40\\udc01\\udb40\\udc20-\\udb40\\udc7f]*$\"},\"type\":{\"type\":\"string\",\"pattern\":\"^[A-Za-z0-9_.:-]{1,128}$\"},\"current\":{\"type\":\"integer\",\"minimum\":0,\"maximum\":9007199254740991},\"target\":{\"type\":\"integer\",\"minimum\":0,\"maximum\":9007199254740991}},\"required\":[\"id\",\"description\",\"type\",\"current\",\"target\"],\"additionalProperties\":false},\"FollowEvent\":{\"type\":\"object\",\"properties\":{\"id\":{\"type\":\"string\",\"pattern\":\"^[A-Za-z0-9_.:-]{1,128}$\"},\"user_id\":{\"type\":\"string\",\"pattern\":\"^[A-Za-z0-9_.:-]{1,128}$\"},\"display_name\":{\"type\":\"string\",\"maxLength\":256,\"pattern\":\"^[^\\\\u0000-\\\\u001f\\\\u007f-\\\\u009f\\u00ad\\u0600-\\u0605\\u061c\\u06dd\\u070f\\u0890-\\u0891\\u08e2\\u180e\\u200b-\\u200f\\u202a-\\u202e\\u2060-\\u2064\\u2066-\\u206f\\ufeff\\ufff9-\\ufffb\\ud804\\udcbd\\ud804\\udccd\\ud80d\\udc30-\\ud80d\\udc3f\\ud82f\\udca0-\\ud82f\\udca3\\ud834\\udd73-\\ud834\\udd7a\\udb40\\udc01\\udb40\\udc20-\\udb40\\udc7f]*$\"},\"followed_at\":{\"type\":\"integer\",\"minimum\":0,\"maximum\":9007199254740991}},\"required\":[\"id\",\"user_id\",\"display_name\",\"followed_at\"],\"additionalProperties\":false},\"SourceData\":{\"type\":\"object\",\"properties\":{\"count\":{\"anyOf\":[{\"type\":\"integer\",\"minimum\":0,\"maximum\":9007199254740991},{\"type\":\"null\"}]},\"followers\":{\"type\":\"array\",\"items\":{\"$ref\":\"#/$defs/Follower\"},\"maxItems\":50},\"goals\":{\"type\":\"array\",\"items\":{\"$ref\":\"#/$defs/Goal\"},\"maxItems\":50},\"events\":{\"type\":\"array\",\"items\":{\"$ref\":\"#/$defs/FollowEvent\"},\"maxItems\":50}},\"required\":[],\"additionalProperties\":false},\"SourceSnapshot\":{\"type\":\"object\",\"properties\":{\"schema_version\":{\"const\":1},\"provider\":{\"type\":\"string\",\"pattern\":\"^[A-Za-z0-9_.:-]{1,128}$\"},\"account_id\":{\"type\":\"string\",\"pattern\":\"^[A-Za-z0-9_.:-]{1,128}$\"},\"source_id\":{\"$ref\":\"#/$defs/SourceId\"},\"revision\":{\"type\":\"integer\",\"minimum\":0,\"maximum\":9007199254740991},\"observed_at\":{\"type\":\"integer\",\"minimum\":0,\"maximum\":9007199254740991},\"fetched_at\":{\"type\":\"integer\",\"minimum\":0,\"maximum\":9007199254740991},\"stale_after\":{\"type\":\"integer\",\"minimum\":0,\"maximum\":9007199254740991},\"status\":{\"$ref\":\"#/$defs/Status\"},\"data\":{\"$ref\":\"#/$defs/SourceData\"}},\"required\":[\"schema_version\",\"provider\",\"account_id\",\"source_id\",\"revision\",\"observed_at\",\"fetched_at\",\"stale_after\",\"status\",\"data\"],\"additionalProperties\":false,\"oneOf\":[{\"properties\":{\"source_id\":{\"const\":\"follower_count\"},\"data\":{\"type\":\"object\",\"properties\":{\"count\":{\"anyOf\":[{\"type\":\"integer\",\"minimum\":0,\"maximum\":9007199254740991},{\"type\":\"null\"}]}},\"required\":[],\"additionalProperties\":false}}},{\"properties\":{\"source_id\":{\"const\":\"recent_followers\"},\"data\":{\"type\":\"object\",\"properties\":{\"followers\":{\"type\":\"array\",\"items\":{\"$ref\":\"#/$defs/Follower\"},\"maxItems\":50}},\"required\":[],\"additionalProperties\":false}}},{\"properties\":{\"source_id\":{\"const\":\"creator_goals\"},\"data\":{\"type\":\"object\",\"properties\":{\"goals\":{\"type\":\"array\",\"items\":{\"$ref\":\"#/$defs/Goal\"},\"maxItems\":50}},\"required\":[],\"additionalProperties\":false}}},{\"properties\":{\"source_id\":{\"const\":\"follow_alerts\"},\"data\":{\"type\":\"object\",\"properties\":{\"events\":{\"type\":\"array\",\"items\":{\"$ref\":\"#/$defs/FollowEvent\"},\"maxItems\":50}},\"required\":[],\"additionalProperties\":false}}}]},\"SourceBinding\":{\"type\":\"object\",\"properties\":{\"schema_version\":{\"const\":1},\"provider\":{\"type\":\"string\",\"pattern\":\"^[A-Za-z0-9_.:-]{1,128}$\"},\"account_id\":{\"type\":\"string\",\"pattern\":\"^[A-Za-z0-9_.:-]{1,128}$\"},\"source_id\":{\"$ref\":\"#/$defs/SourceId\"},\"fields\":{\"type\":\"array\",\"minItems\":1,\"maxItems\":1,\"uniqueItems\":true,\"items\":{\"enum\":[\"count\",\"followers\",\"goals\",\"events\"]}}},\"required\":[\"schema_version\",\"provider\",\"account_id\",\"source_id\",\"fields\"],\"additionalProperties\":false},\"SourceGrants\":{\"type\":\"object\",\"properties\":{\"provider\":{\"type\":\"string\",\"pattern\":\"^[A-Za-z0-9_.:-]{1,128}$\"},\"account_id\":{\"type\":\"string\",\"pattern\":\"^[A-Za-z0-9_.:-]{1,128}$\"},\"revision\":{\"type\":\"integer\",\"minimum\":0,\"maximum\":9007199254740991},\"authorized_sources\":{\"type\":\"array\",\"items\":{\"$ref\":\"#/$defs/SourceId\"},\"maxItems\":50,\"uniqueItems\":true},\"local_sources\":{\"type\":\"object\",\"propertyNames\":{\"$ref\":\"#/$defs/SourceId\"},\"additionalProperties\":{\"type\":\"array\",\"minItems\":0,\"maxItems\":1,\"uniqueItems\":true,\"items\":{\"enum\":[\"count\",\"followers\",\"goals\",\"events\"]}}},\"mcp_sources\":{\"type\":\"object\",\"propertyNames\":{\"$ref\":\"#/$defs/SourceId\"},\"additionalProperties\":{\"type\":\"array\",\"minItems\":0,\"maxItems\":1,\"uniqueItems\":true,\"items\":{\"enum\":[\"count\",\"followers\",\"goals\",\"events\"]}}}},\"required\":[\"provider\",\"account_id\",\"revision\",\"authorized_sources\",\"local_sources\",\"mcp_sources\"],\"additionalProperties\":false},\"AccountConnection\":{\"type\":\"object\",\"properties\":{\"provider\":{\"type\":\"string\",\"pattern\":\"^[A-Za-z0-9_.:-]{1,128}$\"},\"account_id\":{\"type\":\"string\",\"pattern\":\"^[A-Za-z0-9_.:-]{1,128}$\"},\"display_identity\":{\"type\":\"string\",\"maxLength\":256,\"pattern\":\"^[^\\\\u0000-\\\\u001f\\\\u007f-\\\\u009f\\u00ad\\u0600-\\u0605\\u061c\\u06dd\\u070f\\u0890-\\u0891\\u08e2\\u180e\\u200b-\\u200f\\u202a-\\u202e\\u2060-\\u2064\\u2066-\\u206f\\ufeff\\ufff9-\\ufffb\\ud804\\udcbd\\ud804\\udccd\\ud80d\\udc30-\\ud80d\\udc3f\\ud82f\\udca0-\\ud82f\\udca3\\ud834\\udd73-\\ud834\\udd7a\\udb40\\udc01\\udb40\\udc20-\\udb40\\udc7f]*$\"},\"granted_capabilities\":{\"type\":\"array\",\"items\":{\"$ref\":\"#/$defs/SourceId\"},\"maxItems\":50,\"uniqueItems\":true},\"health\":{\"$ref\":\"#/$defs/Status\"},\"connected_at\":{\"type\":\"integer\",\"minimum\":0,\"maximum\":9007199254740991},\"updated_at\":{\"type\":\"integer\",\"minimum\":0,\"maximum\":9007199254740991}},\"required\":[\"provider\",\"account_id\",\"display_identity\",\"granted_capabilities\",\"health\",\"connected_at\",\"updated_at\"],\"additionalProperties\":false},\"ProviderDescriptor\":{\"type\":\"object\",\"properties\":{\"provider\":{\"type\":\"string\",\"pattern\":\"^[A-Za-z0-9_.:-]{1,128}$\"},\"display_name\":{\"type\":\"string\",\"maxLength\":256,\"pattern\":\"^[^\\\\u0000-\\\\u001f\\\\u007f-\\\\u009f\\u00ad\\u0600-\\u0605\\u061c\\u06dd\\u070f\\u0890-\\u0891\\u08e2\\u180e\\u200b-\\u200f\\u202a-\\u202e\\u2060-\\u2064\\u2066-\\u206f\\ufeff\\ufff9-\\ufffb\\ud804\\udcbd\\ud804\\udccd\\ud80d\\udc30-\\ud80d\\udc3f\\ud82f\\udca0-\\ud82f\\udca3\\ud834\\udd73-\\ud834\\udd7a\\udb40\\udc01\\udb40\\udc20-\\udb40\\udc7f]*$\"},\"runtime_owner\":{\"$ref\":\"#/$defs/RuntimeOwner\"},\"auth_method\":{\"$ref\":\"#/$defs/AuthMethod\"},\"capability_scopes\":{\"type\":\"object\",\"propertyNames\":{\"$ref\":\"#/$defs/SourceId\"},\"additionalProperties\":{\"type\":\"array\",\"maxItems\":8,\"uniqueItems\":true,\"items\":{\"enum\":[\"moderator:read:followers\",\"channel:read:goals\"]}}},\"source_schemas\":{\"type\":\"object\",\"propertyNames\":{\"$ref\":\"#/$defs/SourceId\"},\"additionalProperties\":{\"const\":1}}},\"required\":[\"provider\",\"display_name\",\"runtime_owner\",\"auth_method\",\"capability_scopes\",\"source_schemas\"],\"additionalProperties\":false}}}").getAsJsonObject();
    private IntegrationJson() {}
    public static JsonObject schema() { return SCHEMA.deepCopy(); }
    public static SourceSnapshot parseSnapshot(String json) { return parse(json, SourceSnapshot.class); }
    public static <T> T parse(String json, Class<T> type) {
        try {
            if (json == null || json.getBytes(StandardCharsets.UTF_8).length > MAX_BYTES) throw bad();
            JsonReader reader = new JsonReader(new StringReader(json));
            reader.setStrictness(Strictness.STRICT);
            JsonElement tree = readTree(reader, 0);
            if (reader.peek() != JsonToken.END_DOCUMENT) throw bad();
            JsonElement definition = SCHEMA.getAsJsonObject("$defs").get(type.getSimpleName());
            if (definition == null) throw bad();
            check(tree, definition.getAsJsonObject());
            checkDisplay(tree);
            T result = GSON.fromJson(tree, type);
            semantics(result);
            return result;
        } catch (Exception e) { throw bad(); }
    }
    public static String toJson(Object value) {
        String json = GSON.toJson(value);
        parse(json, value.getClass());
        return json;
    }
    public static void validate(Object value) {
        if (value == null) throw bad();
        parse(GSON.toJson(value), value.getClass());
    }
    private static IntegrationException bad() { return new IntegrationException(IntegrationError.INVALID_DATA); }
    private static JsonElement readTree(JsonReader r, int depth) throws java.io.IOException {
        if (depth > 24) throw bad();
        switch (r.peek()) {
            case BEGIN_OBJECT: {
                JsonObject out = new JsonObject(); r.beginObject();
                while (r.hasNext()) { String key = r.nextName(); if (out.has(key)) throw bad(); out.add(key, readTree(r, depth + 1)); }
                r.endObject(); return out;
            }
            case BEGIN_ARRAY: {
                JsonArray out = new JsonArray(); r.beginArray();
                while (r.hasNext()) { if (out.size() >= MAX_ENTRIES) throw bad(); out.add(readTree(r, depth + 1)); }
                r.endArray(); return out;
            }
            case STRING: return new JsonPrimitive(r.nextString());
            case NUMBER: { String n = r.nextString(); if (!n.matches("0|[1-9][0-9]*")) throw bad(); return new JsonPrimitive(new java.math.BigDecimal(n)); }
            case BOOLEAN: return new JsonPrimitive(r.nextBoolean());
            case NULL: r.nextNull(); return JsonNull.INSTANCE;
            default: throw bad();
        }
    }
    // Implements only keywords present in this fixed v1 schema; no external references or downloads.
    private static void check(JsonElement value, JsonObject s) {
        if (s.has("$ref")) { check(value, SCHEMA.getAsJsonObject("$defs").getAsJsonObject(s.get("$ref").getAsString().substring(8))); return; }
        if (s.has("const") && !s.get("const").equals(value)) throw bad();
        if (s.has("enum")) { boolean found = false; for (var e : s.getAsJsonArray("enum")) found |= e.equals(value); if (!found) throw bad(); }
        for (String key : List.of("anyOf", "oneOf")) if (s.has(key)) {
            int matches = 0; for (var variant : s.getAsJsonArray(key)) try { check(value, variant.getAsJsonObject()); matches++; } catch (IntegrationException ignored) {}
            if (matches == 0 || (key.equals("oneOf") && matches != 1)) throw bad();
        }
        if (s.has("type")) {
            boolean valid = switch (s.get("type").getAsString()) {
                case "object" -> value.isJsonObject(); case "array" -> value.isJsonArray(); case "null" -> value.isJsonNull();
                case "string" -> value.isJsonPrimitive() && value.getAsJsonPrimitive().isString();
                case "integer" -> value.isJsonPrimitive() && value.getAsJsonPrimitive().isNumber() && value.getAsBigDecimal().stripTrailingZeros().scale() <= 0;
                default -> false;
            }; if (!valid) throw bad();
        }
        if (value.isJsonPrimitive() && value.getAsJsonPrimitive().isNumber()) {
            var n = value.getAsBigDecimal();
            if (s.has("minimum") && n.compareTo(s.get("minimum").getAsBigDecimal()) < 0 || s.has("maximum") && n.compareTo(s.get("maximum").getAsBigDecimal()) > 0) throw bad();
        }
        if (value.isJsonPrimitive() && value.getAsJsonPrimitive().isString()) {
            String t = value.getAsString();
            if (s.has("maxLength") && t.codePointCount(0,t.length()) > s.get("maxLength").getAsInt()) throw bad();
            if (s.has("pattern") && !java.util.regex.Pattern.compile(s.get("pattern").getAsString()).matcher(t).matches()) throw bad();
        }
        if (value.isJsonArray()) {
            var a = value.getAsJsonArray();
            if (s.has("maxItems") && a.size() > s.get("maxItems").getAsInt() || s.has("minItems") && a.size() < s.get("minItems").getAsInt()) throw bad();
            if (s.has("uniqueItems") && new HashSet<>(a.asList()).size() != a.size()) throw bad();
            if (s.has("items")) for (var e : a) check(e,s.getAsJsonObject("items"));
        }
        if (value.isJsonObject()) {
            var o = value.getAsJsonObject();
            if (s.has("required")) for (var r : s.getAsJsonArray("required")) if (!o.has(r.getAsString())) throw bad();
            JsonObject properties = s.has("properties") ? s.getAsJsonObject("properties") : new JsonObject();
            for (var e : o.entrySet()) {
                if (s.has("propertyNames")) check(new JsonPrimitive(e.getKey()),s.getAsJsonObject("propertyNames"));
                if (properties.has(e.getKey())) check(e.getValue(), properties.getAsJsonObject(e.getKey()));
                else if (s.has("additionalProperties")) {
                    var extra = s.get("additionalProperties"); if (extra.isJsonPrimitive() && !extra.getAsBoolean()) throw bad();
                    if (extra.isJsonObject()) check(e.getValue(),extra.getAsJsonObject());
                }
            }
        }
    }
    private static void checkDisplay(JsonElement tree) {
        if (tree.isJsonObject()) for (var e : tree.getAsJsonObject().entrySet()) checkDisplay(e.getValue());
        else if (tree.isJsonArray()) for (var e : tree.getAsJsonArray()) checkDisplay(e);
        else if (tree.isJsonPrimitive() && tree.getAsJsonPrimitive().isString()) {
            String t=tree.getAsString(); if (!t.equals(sanitizeDisplay(t))) throw bad();
        }
    }
    public static String sanitizeDisplay(String text) {
        if (text == null) return "";
        StringBuilder out = new StringBuilder();
        text.codePoints().filter(c -> !Character.isISOControl(c) && !isFormat(c) && Character.getType(c) != Character.SURROGATE)
            .limit(MAX_DISPLAY_CODE_POINTS).forEach(out::appendCodePoint);
        return out.toString();
    }
    private static boolean isFormat(int c) { return (c >= 173 && c <= 173) || (c >= 1536 && c <= 1541) || (c >= 1564 && c <= 1564) || (c >= 1757 && c <= 1757) || (c >= 1807 && c <= 1807) || (c >= 2192 && c <= 2193) || (c >= 2274 && c <= 2274) || (c >= 6158 && c <= 6158) || (c >= 8203 && c <= 8207) || (c >= 8234 && c <= 8238) || (c >= 8288 && c <= 8292) || (c >= 8294 && c <= 8303) || (c >= 65279 && c <= 65279) || (c >= 65529 && c <= 65531) || (c >= 69821 && c <= 69821) || (c >= 69837 && c <= 69837) || (c >= 78896 && c <= 78911) || (c >= 113824 && c <= 113827) || (c >= 119155 && c <= 119162) || (c >= 917505 && c <= 917505) || (c >= 917536 && c <= 917631); }
    private static void semantics(Object value) {
        if (value instanceof SourceSnapshot s && (s.observedAt() > s.fetchedAt() || s.fetchedAt() > s.staleAfter())) throw bad();
        if (value instanceof SourceBinding b && !b.fields().equals(Set.of(field(b.sourceId())))) throw bad();
        if (value instanceof SourceGrants g) {
            for (var grants : List.of(g.localSources(), g.mcpSources())) for (var e : grants.entrySet())
                if (!e.getValue().isEmpty() && !e.getValue().equals(Set.of(field(e.getKey())))) throw bad();
        }
    }
    public static String field(SourceId id) { return switch (id) {
        case FOLLOWER_COUNT -> "count"; case RECENT_FOLLOWERS -> "followers"; case CREATOR_GOALS -> "goals"; case FOLLOW_ALERTS -> "events";
    }; }
    public static ProviderDescriptor twitchDescriptor() {
        var scopes = Map.of(SourceId.FOLLOWER_COUNT, Set.<String>of(), SourceId.RECENT_FOLLOWERS, Set.of("moderator:read:followers"),
            SourceId.FOLLOW_ALERTS, Set.of("moderator:read:followers"), SourceId.CREATOR_GOALS, Set.of("channel:read:goals"));
        return new ProviderDescriptor("twitch", "Twitch", RuntimeOwner.TV, AuthMethod.DEVICE_CODE, scopes,
            Map.of(SourceId.FOLLOWER_COUNT,1,SourceId.RECENT_FOLLOWERS,1,SourceId.FOLLOW_ALERTS,1,SourceId.CREATOR_GOALS,1));
    }
}
