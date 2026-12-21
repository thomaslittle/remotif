package com.gathin.tvhome.core.alerts;

import com.google.gson.JsonObject;
import java.nio.charset.StandardCharsets;

/** Immutable display data. Adapters must supply opaque, non-secret identities. */
public final class AlertEvent {
    public static final String ALLOWANCE_EXHAUSTED = "allowance_exhausted";
    public static final String SUNSET = "sunset";
    public static final String GITHUB_PUSH = "github_push";
    public static final long FRESHNESS_MS = 120_000;
    public final int schemaVersion = 1;
    public final String provider, bindingGeneration, kind, key, title, body, coalesceKey;
    public final long occurredAtMs, observedAtMs, expiresAtMs, dedupeUntilMs;
    public final int priority;

    public AlertEvent(String provider, String bindingGeneration, String kind, String key,
                      long occurredAtMs, long observedAtMs, long expiresAtMs, int priority,
                      String title, String body, String coalesceKey) {
        this(provider, bindingGeneration, kind, key, occurredAtMs, observedAtMs, expiresAtMs,
                priority, title, body, coalesceKey, 0);
    }

    private AlertEvent(String provider, String bindingGeneration, String kind, String key,
                       long occurredAtMs, long observedAtMs, long expiresAtMs, int priority,
                       String title, String body, String coalesceKey, long dedupeUntilMs) {
        this.provider = identity(provider); this.bindingGeneration = identity(bindingGeneration);
        this.kind = identity(kind); this.key = identity(key);
        this.coalesceKey = coalesceKey == null ? null : identity(coalesceKey);
        if (occurredAtMs < 0 || observedAtMs < occurredAtMs || expiresAtMs <= occurredAtMs
                || priority < 0 || priority > 3) throw new IllegalArgumentException("Invalid event bounds");
        this.occurredAtMs = occurredAtMs; this.observedAtMs = observedAtMs;
        this.expiresAtMs = Math.min(expiresAtMs, add(occurredAtMs, FRESHNESS_MS));
        this.priority = priority; this.title = text(title, 120); this.body = text(body, 300);
        this.dedupeUntilMs = dedupeUntilMs;
        JsonObject payload = new JsonObject();
        payload.addProperty("schemaVersion", 1); payload.addProperty("provider", this.provider);
        payload.addProperty("bindingGeneration", this.bindingGeneration); payload.addProperty("kind", this.kind);
        payload.addProperty("key", this.key); payload.addProperty("occurredAtMs", occurredAtMs);
        payload.addProperty("observedAtMs", observedAtMs); payload.addProperty("expiresAtMs", this.expiresAtMs);
        payload.addProperty("priority", priority); payload.addProperty("title", this.title);
        payload.addProperty("body", this.body); payload.addProperty("coalesceKey", this.coalesceKey);
        payload.addProperty("dedupeUntilMs", dedupeUntilMs);
        if (payload.toString().getBytes(StandardCharsets.UTF_8).length > 4096)
            throw new IllegalArgumentException("Alert exceeds 4 KiB");
    }

    /** Allowance adapter supplies the actual reset boundary, never a raw account identifier. */
    public AlertEvent withDedupeUntilMs(long resetAtMs) {
        if (resetAtMs <= occurredAtMs) throw new IllegalArgumentException("Reset must follow occurrence");
        return new AlertEvent(provider, bindingGeneration, kind, key, occurredAtMs, observedAtMs,
                expiresAtMs, priority, title, body, coalesceKey, resetAtMs);
    }

    static String identity(String value) {
        if (value == null || value.isBlank() || value.length() > 256
                || value.codePoints().anyMatch(cp -> Character.isISOControl(cp)
                || Character.getType(cp) == Character.FORMAT || Character.getType(cp) == Character.SURROGATE))
            throw new IllegalArgumentException("Invalid opaque identity");
        return value;
    }

    static String text(String value, int limit) {
        if (value == null) return "";
        StringBuilder result = new StringBuilder();
        value.codePoints().filter(cp -> !Character.isISOControl(cp)
                && Character.getType(cp) != Character.FORMAT && Character.getType(cp) != Character.SURROGATE)
                .limit(limit).forEach(result::appendCodePoint);
        return result.toString();
    }

    static long add(long a, long b) { return a > Long.MAX_VALUE - b ? Long.MAX_VALUE : a + b; }
    boolean fresh(long now) {
        return occurredAtMs <= now && observedAtMs <= now && now < expiresAtMs
                && now - occurredAtMs < FRESHNESS_MS;
    }
}
