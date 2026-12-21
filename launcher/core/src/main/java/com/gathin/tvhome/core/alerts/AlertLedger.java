package com.gathin.tvhome.core.alerts;

import com.google.gson.*;
import java.nio.charset.StandardCharsets;
import java.security.*;
import java.util.*;

/** Bounded, payload-free persistence. The Android boundary owns atomic file replacement. */
public final class AlertLedger {
    public static final int MAX_RECORDS = 512;
    private static final long DAY = 86_400_000L, MAX_RETENTION = 35*DAY;
    private final LinkedHashMap<String,Long> records = new LinkedHashMap<>();
    private final LinkedHashMap<String,Watermark> watermarks = new LinkedHashMap<>();
    private boolean reseed = true;

    public synchronized boolean needsReseed() { return reseed; }
    /** Call only after all active adapters have silently seeded their current snapshots. */
    public synchronized void markSeeded() { reseed=false; }
    public synchronized int size() { return records.size()+watermarks.size(); }
    public synchronized boolean contains(AlertEvent event,long nowMs) { prune(nowMs);return records.containsKey(eventKey(event)); }
    public synchronized void record(AlertEvent event,long nowMs) { record(event,nowMs,event.dedupeUntilMs); }
    public synchronized void record(AlertEvent event,long nowMs,long resetAtMs) {
        prune(nowMs);
        long retention=AlertEvent.ALLOWANCE_EXHAUSTED.equals(event.kind)?MAX_RETENTION:
                AlertEvent.SUNSET.equals(event.kind)?2*DAY:DAY;
        long until=AlertEvent.add(event.occurredAtMs,retention);
        if(AlertEvent.ALLOWANCE_EXHAUSTED.equals(event.kind)&&resetAtMs>event.occurredAtMs)until=Math.min(until,resetAtMs);
        if(until>nowMs){records.put(eventKey(event),until);trim();}
    }
    public synchronized long watermark(String provider,String binding,long nowMs) {
        prune(nowMs);Watermark w=watermarks.get(sourceKey(provider,binding));return w==null?-1:w.at;
    }
    public synchronized void advanceWatermark(String provider,String binding,long occurredAtMs,long nowMs) {
        if(occurredAtMs<0||occurredAtMs>nowMs)return;
        prune(nowMs);String key=sourceKey(provider,binding);Watermark w=watermarks.get(key);
        if(w==null||occurredAtMs>w.at)watermarks.put(key,new Watermark(occurredAtMs,AlertEvent.add(nowMs,DAY)));
        // Reserve at most 128 source slots; missing source watermarks always require silent adapter seed.
        while(watermarks.size()>128)watermarks.remove(watermarks.keySet().iterator().next());
        trim();
    }
    public synchronized String encode(long nowMs) {
        prune(nowMs);JsonObject o=new JsonObject();o.addProperty("schemaVersion",1);
        JsonArray a=new JsonArray();records.forEach((k,v)->{JsonObject r=new JsonObject();r.addProperty("key",k);r.addProperty("expiresAtMs",v);a.add(r);});
        o.add("records",a);JsonArray b=new JsonArray();watermarks.forEach((k,v)->{
            JsonObject r=new JsonObject();r.addProperty("key",k);r.addProperty("occurredAtMs",v.at);r.addProperty("expiresAtMs",v.until);b.add(r);
        });o.add("watermarks",b);return o.toString();
    }
    public static AlertLedger decode(String json,long nowMs) {
        AlertLedger l=new AlertLedger();
        try {
            if(json==null||json.length()>131072||nowMs<0)return l;
            JsonObject o=AlertPreferences.object(JsonParser.parseString(json));
            AlertPreferences.fields(o,Set.of("schemaVersion","records","watermarks"));
            if(AlertPreferences.number(o,"schemaVersion",0)!=1||!o.has("records")||!o.has("watermarks"))return l;
            JsonArray a=o.getAsJsonArray("records"), b=o.getAsJsonArray("watermarks");
            if(a.size()+b.size()>MAX_RECORDS||b.size()>128)return l;
            for(JsonElement e:a){
                JsonObject r=AlertPreferences.object(e);AlertPreferences.fields(r,Set.of("key","expiresAtMs"));
                String k=hashKey(r);long until=integer(r,"expiresAtMs");
                if(until<0||until>AlertEvent.add(nowMs,MAX_RETENTION)||l.records.containsKey(k))return new AlertLedger();
                if(until>nowMs)l.records.put(k,until);
            }
            for(JsonElement e:b){
                JsonObject r=AlertPreferences.object(e);AlertPreferences.fields(r,Set.of("key","occurredAtMs","expiresAtMs"));
                String k=hashKey(r);long at=integer(r,"occurredAtMs"),until=integer(r,"expiresAtMs");
                if(at<0||at>nowMs||until<at||until>AlertEvent.add(nowMs,DAY)||l.watermarks.containsKey(k))return new AlertLedger();
                if(until>nowMs)l.watermarks.put(k,new Watermark(at,until));
            }
            return l;
        }catch(RuntimeException e){return new AlertLedger();}
    }
    private static String hashKey(JsonObject o) {
        String k=AlertPreferences.string(o,"key","");if(!k.matches("[a-f0-9]{64}"))throw new IllegalArgumentException("Invalid ledger key");return k;
    }
    private static long integer(JsonObject o,String k) {
        JsonElement e=o.get(k);if(e==null||!e.isJsonPrimitive()||!e.getAsJsonPrimitive().isNumber())throw new IllegalArgumentException("Invalid ledger time");
        return e.getAsBigDecimal().longValueExact();
    }
    private void prune(long now) { records.values().removeIf(t->t<=now);watermarks.values().removeIf(w->w.until<=now); }
    private void trim() {while(size()>MAX_RECORDS&&!records.isEmpty())records.remove(records.keySet().iterator().next());}
    static String eventKey(AlertEvent e) {return hash(e.provider,e.bindingGeneration,e.kind,e.key);}
    static String sourceKey(String provider,String binding) {return hash(provider,binding);}
    static String hash(String... parts) {
        try {
            MessageDigest d=MessageDigest.getInstance("SHA-256");
            for(String p:parts){d.update(p.getBytes(StandardCharsets.UTF_8));d.update((byte)0);}
            StringBuilder out=new StringBuilder(64);for(byte b:d.digest())out.append(String.format(Locale.ROOT,"%02x",b&255));return out.toString();
        }catch(NoSuchAlgorithmException e){throw new IllegalStateException(e);}
    }
    private static final class Watermark {final long at,until;Watermark(long at,long until){this.at=at;this.until=until;}}
}
