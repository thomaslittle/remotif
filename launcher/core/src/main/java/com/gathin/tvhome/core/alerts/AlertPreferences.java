package com.gathin.tvhome.core.alerts;

import com.google.gson.*;
import java.time.*;
import java.util.*;

/** Selected-TV policy only: these preferences never grant provider access. */
public final class AlertPreferences {
    public final int schemaVersion = 1;
    public final boolean enabled, soundEnabled;
    public final Set<String> enabledKinds;
    public final Map<String,SourceBinding> sourceBindings;
    public final String position;
    public final int durationSeconds;
    public final QuietHours quietHours;
    private static final Set<String> KINDS = Set.of(AlertEvent.ALLOWANCE_EXHAUSTED, AlertEvent.SUNSET, AlertEvent.GITHUB_PUSH);

    private AlertPreferences(JsonObject o) {
        fields(o, Set.of("schemaVersion","enabled","enabledKinds","sourceBindings","position","durationSeconds","soundEnabled","quietHours"));
        if (number(o,"schemaVersion",1) != 1) throw new IllegalArgumentException("Unsupported preference version");
        enabled = bool(o,"enabled",false); soundEnabled = bool(o,"soundEnabled",false);
        enabledKinds = strings(o,"enabledKinds",Set.of(AlertEvent.ALLOWANCE_EXHAUSTED,AlertEvent.SUNSET),KINDS);
        sourceBindings = bindings(o);
        position = string(o,"position","top_right");
        if (!Set.of("top_right","top_left","bottom_right","bottom_left").contains(position))
            throw new IllegalArgumentException("Invalid position");
        durationSeconds = number(o,"durationSeconds",6);
        if (durationSeconds != 4 && durationSeconds != 6 && durationSeconds != 8)
            throw new IllegalArgumentException("Invalid duration");
        quietHours = o.has("quietHours") ? new QuietHours(object(o.get("quietHours"))) : null;
    }

    public static AlertPreferences parse(String json) {
        try {
            if (json == null || json.length() > 32768) throw new IllegalArgumentException("Invalid preferences");
            return new AlertPreferences(object(JsonParser.parseString(json)));
        } catch (RuntimeException e) { throw new IllegalArgumentException("Invalid alert preferences",e); }
    }

    public String toJson() {
        JsonObject o = new JsonObject();o.addProperty("schemaVersion",1);o.addProperty("enabled",enabled);
        o.add("enabledKinds",array(enabledKinds));
        JsonArray sources=new JsonArray();sourceBindings.values().forEach(b->sources.add(b.json()));o.add("sourceBindings",sources);
        o.addProperty("position",position);o.addProperty("durationSeconds",durationSeconds);o.addProperty("soundEnabled",soundEnabled);
        if (quietHours != null) o.add("quietHours",quietHours.json());
        return o.toString();
    }

    public boolean isQuiet(long wallMs) { return quietHours != null && quietHours.contains(wallMs); }

    /** Selection and filters only; never credentials, provider grants or raw account IDs. */
    public static final class SourceBinding {
        public final String provider, bindingGeneration;
        public final Set<String> repositories;
        private SourceBinding(JsonObject o) {
            fields(o,Set.of("provider","bindingGeneration","repositories"));
            provider=AlertEvent.identity(string(o,"provider",null));
            bindingGeneration=AlertEvent.identity(string(o,"bindingGeneration",null));
            repositories=strings(o,"repositories",Set.of(),null);
        }
        JsonObject json() {
            JsonObject o=new JsonObject();o.addProperty("provider",provider);o.addProperty("bindingGeneration",bindingGeneration);
            o.add("repositories",array(repositories));return o;
        }
    }
    private static Map<String,SourceBinding> bindings(JsonObject o) {
        TreeMap<String,SourceBinding> values=new TreeMap<>();
        if(o.has("sourceBindings")) {
            JsonElement e=o.get("sourceBindings");
            if(!e.isJsonArray()||e.getAsJsonArray().size()>128)throw new IllegalArgumentException("Invalid bindings");
            for(JsonElement item:e.getAsJsonArray()) {
                SourceBinding b=new SourceBinding(object(item));
                if(values.put(b.bindingGeneration,b)!=null)throw new IllegalArgumentException("Duplicate binding");
            }
        }
        return Collections.unmodifiableMap(values);
    }

    public static final class QuietHours {
        public final boolean enabled;
        public final LocalTime start, end;
        public final ZoneId zone;
        private QuietHours(JsonObject o) {
            fields(o,Set.of("enabled","start","end","zone")); enabled=bool(o,"enabled",false);
            // Explicit TV timezone and interval are required even when saved disabled.
            String a=string(o,"start",null), b=string(o,"end",null), z=string(o,"zone",null);
            if (a == null || b == null || z == null || !a.matches("\\d{2}:\\d{2}") || !b.matches("\\d{2}:\\d{2}"))
                throw new IllegalArgumentException("Quiet hours need interval and TV timezone");
            start=LocalTime.parse(a);end=LocalTime.parse(b);zone=ZoneId.of(z);
            if(start.equals(end))throw new IllegalArgumentException("Empty quiet hours");
        }
        boolean contains(long wallMs) {
            if(!enabled)return false;
            LocalTime t=Instant.ofEpochMilli(wallMs).atZone(zone).toLocalTime();
            return start.isBefore(end) ? !t.isBefore(start)&&t.isBefore(end) : !t.isBefore(start)||t.isBefore(end);
        }
        JsonObject json() {
            JsonObject o=new JsonObject();o.addProperty("enabled",enabled);o.addProperty("start",start.toString());
            o.addProperty("end",end.toString());o.addProperty("zone",zone.getId());return o;
        }
    }

    static void fields(JsonObject o, Set<String> allowed) {
        if(!allowed.containsAll(o.keySet()))throw new IllegalArgumentException("Unknown field");
    }
    static JsonObject object(JsonElement e) {
        if(e==null || !e.isJsonObject())throw new IllegalArgumentException("Expected object");return e.getAsJsonObject();
    }
    static String string(JsonObject o,String key,String fallback) {
        if(!o.has(key))return fallback;JsonElement e=o.get(key);
        if(!e.isJsonPrimitive()||!e.getAsJsonPrimitive().isString())throw new IllegalArgumentException("Expected string");
        return e.getAsString();
    }
    static boolean bool(JsonObject o,String key,boolean fallback) {
        if(!o.has(key))return fallback;JsonElement e=o.get(key);
        if(!e.isJsonPrimitive()||!e.getAsJsonPrimitive().isBoolean())throw new IllegalArgumentException("Expected boolean");
        return e.getAsBoolean();
    }
    static int number(JsonObject o,String key,int fallback) {
        if(!o.has(key))return fallback;JsonElement e=o.get(key);
        if(!e.isJsonPrimitive()||!e.getAsJsonPrimitive().isNumber())throw new IllegalArgumentException("Expected integer");
        try { return e.getAsBigDecimal().intValueExact(); }catch(ArithmeticException ex){throw new IllegalArgumentException("Expected integer",ex);}
    }
    private static Set<String> strings(JsonObject o,String key,Set<String> fallback,Set<String> allowed) {
        if(!o.has(key))return Collections.unmodifiableSet(new TreeSet<>(fallback));
        JsonElement e=o.get(key);if(!e.isJsonArray()||e.getAsJsonArray().size()>128)throw new IllegalArgumentException("Invalid list");
        TreeSet<String> values=new TreeSet<>();
        for(JsonElement item:e.getAsJsonArray()) {
            if(!item.isJsonPrimitive()||!item.getAsJsonPrimitive().isString())throw new IllegalArgumentException("Expected string");
            String s=AlertEvent.identity(item.getAsString());
            if(allowed!=null&&!allowed.contains(s))throw new IllegalArgumentException("Unsupported event kind");
            if(!values.add(s))throw new IllegalArgumentException("Duplicate list entry");
        }
        return Collections.unmodifiableSet(values);
    }
    private static JsonArray array(Set<String> values) {JsonArray a=new JsonArray();values.forEach(a::add);return a;}
}
