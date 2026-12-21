package com.gathin.tvhome.design.widgets;
import java.util.LinkedHashSet;

/**
 * Bounded no-replay, quality-independent event deduplication and visual cooldown. The seen cap
 * exceeds the 512-flash snapshot cap, so an id still offered in the two-minute list is never
 * forgotten and tagged twice.
 */
final class GlmGate {
    static final long MAX_AGE=120_000L,COOLDOWN=30_000L;
    static final double MAX_DISTANCE_KM=160;
    final long startedAt;private long lastShown;private final LinkedHashSet<String> seen=new LinkedHashSet<>();
    GlmGate(long startedAt){this.startedAt=startedAt;}
    static final class Event {final String id;final long observedAt,seenAt;final double latitude,longitude,miles;
        Event(String id,long observed,long seen,double lat,double lon,double km){this.id=id;observedAt=observed;seenAt=seen;latitude=lat;longitude=lon;miles=km/1.609344;}}
    Event accept(String id,long observed,long now,double lat,double lon,double homeLat,double homeLon){
        if(id==null||id.isEmpty()||seen.contains(id)||observed<=startedAt||observed>now||now-observed>MAX_AGE)return null;
        if(!Double.isFinite(lat)||!Double.isFinite(lon)||!Double.isFinite(homeLat)||!Double.isFinite(homeLon)||Math.abs(lat)>90||Math.abs(lon)>180||Math.abs(homeLat)>90||Math.abs(homeLon)>180)return null;
        double x=Math.toRadians(lat-homeLat),y=Math.toRadians(lon-homeLon),a=Math.sin(x/2)*Math.sin(x/2)+Math.cos(Math.toRadians(lat))*Math.cos(Math.toRadians(homeLat))*Math.sin(y/2)*Math.sin(y/2);
        double km=12742*Math.asin(Math.min(1,Math.sqrt(a)));
        seen.add(id);if(seen.size()>1024)seen.remove(seen.iterator().next());
        if(km>MAX_DISTANCE_KM||lastShown>0&&(now<lastShown||now-lastShown<COOLDOWN))return null;
        lastShown=now;return new Event(id,observed,now,lat,lon,km);
    }
}
