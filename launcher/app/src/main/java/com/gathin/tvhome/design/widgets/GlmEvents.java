package com.gathin.tvhome.design.widgets;

import com.gathin.tvhome.design.DesignContext;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.time.Instant;
import java.time.ZoneOffset;
import java.time.format.DateTimeFormatter;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Recent individual GOES GLM flash centroids for the design location. Each S3 object is a
 * 20-second L2 frame from NOAA's public archive; files are immutable, bounded to 2 MiB and
 * merged for two minutes so a one-minute poll still shows individual strikes. Blocking: call
 * only from an IO executor.
 */
final class GlmEvents {
    static final long INTERVAL = 20_000L, MAX_AGE = 120_000L;
    private static final int MAX_BYTES = 2 * 1024 * 1024, MAX_FLASHES = 512;
    private static final DateTimeFormatter HOUR = DateTimeFormatter.ofPattern("yyyy/DDD/HH", Locale.US).withZone(ZoneOffset.UTC);
    private static final DateTimeFormatter START = DateTimeFormatter.ofPattern("yyyyDDDHHmmss", Locale.US);
    private static final Pattern KEY = Pattern.compile("(GLM-L2-LCFA/\\d{4}/\\d{3}/\\d{2}/OR_GLM-L2-LCFA_G(?:16|18|19)_s(\\d{14})_e(\\d{14})_c\\d{14}\\.nc)");
    private static final Map<String, Snapshot> CACHE = new LinkedHashMap<>();
    /** Keys with a fetch in flight, so a card and the detail share one request instead of racing. */
    private static final Set<String> LOADING = new LinkedHashSet<>();

    static final class Snapshot {
        final List<GlmDecoder.Flash> flashes;
        final String satellite, state, error;
        final long checkedAt, newest;
        Snapshot(List<GlmDecoder.Flash> flashes,String satellite,String state,String error,long checkedAt,long newest){
            this.flashes=flashes;this.satellite=satellite;this.state=state;this.error=error;this.checkedAt=checkedAt;this.newest=newest;
        }
        boolean usable(){return !flashes.isEmpty() && "fresh".equals(state);}
    }

    /** GOES-18 covers the west, GOES-19 the east; GLM's field does not reach outside the Americas. */
    static String satellite(double lat,double lon){
        if(!Double.isFinite(lat)||!Double.isFinite(lon)||lat<-55||lat>55||lon<-170||lon>-20)return null;
        return lon<-105?"goes18":"goes19";
    }

    /** Latest object whose 20 s window has finished at {@code now}, or null when that hour has none. */
    static String latestKey(String xml,long now){
        if(xml==null)return null;
        Matcher m=KEY.matcher(xml);
        String best=null;long bestAt=Long.MIN_VALUE;
        while(m.find()){
            long at,ends;
            try{at=start(m.group(2));ends=start(m.group(3));}catch(RuntimeException e){continue;}
            if(at>ends||ends>now||at<=bestAt)continue;
            bestAt=at;best=m.group(1);
        }
        return best;
    }

    /** {@code yyyyDDDHHmmss}; the 14th digit of the filename is tenths of a second. */
    private static long start(String digits){
        return java.time.LocalDateTime.parse(digits.substring(0,13),START).toInstant(ZoneOffset.UTC).toEpochMilli();
    }

    /**
     * Blocking. While another thread loads the same key this returns the previous snapshot (or
     * null before the first one), so a card and the detail never duplicate a poll.
     */
    static Snapshot load(DesignContext ctx,DesignContext.Place place,long now){
        if(place==null||!Double.isFinite(place.latitude)||!Double.isFinite(place.longitude))
            return new Snapshot(Collections.emptyList(),"","unavailable","Set a location to view lightning",now,0);
        String satellite=satellite(place.latitude,place.longitude);
        if(satellite==null)return new Snapshot(Collections.emptyList(),"","unavailable","GOES GLM does not cover this location",now,0);
        String key=String.format(Locale.US,"%.2f,%.2f:%s",place.latitude,place.longitude,satellite);
        Snapshot old;
        synchronized(CACHE){
            old=CACHE.get(key);
            if(old!=null && now>=old.checkedAt && now-old.checkedAt<INTERVAL)return old;
            if(!LOADING.add(key))return old;
        }
        try {
            String best=null;
            for(int back=0;back<2&&best==null;back++){
                String prefix="GLM-L2-LCFA/"+HOUR.format(Instant.ofEpochMilli(now-back*3_600_000L))+"/";
                String url="https://noaa-"+satellite+".s3.amazonaws.com/?list-type=2&prefix="
                        +enc(prefix)+"&max-keys=1000";
                String xml=ctx.fetch(url,30_000,"glm-list:"+satellite+":"+prefix);
                best=latestKey(xml,now);
            }
            if(best==null)return remember(key,failed(old,satellite,"No recent GOES GLM frame",now));
            String objectUrl="https://noaa-"+satellite+".s3.amazonaws.com/"+best;
            byte[] bytes=ctx.fetchBytes(objectUrl,6*3_600_000L,MAX_BYTES,"glm:"+best);
            if(bytes==null)return remember(key,failed(old,satellite,"GOES GLM frame unavailable",now));
            List<GlmDecoder.Flash> decoded=GlmDecoder.decode(bytes);
            if(decoded==null)return remember(key,failed(old,satellite,"GOES GLM frame unreadable",now));
            List<GlmDecoder.Flash> merged=merge(old,decoded,place,now);
            long newest=merged.isEmpty()?0:merged.get(merged.size()-1).observedAt;
            String state=merged.isEmpty()||now-newest<=MAX_AGE?"fresh":"stale";
            return remember(key,new Snapshot(merged,satellite,state,null,now,newest));
        }catch(Exception e){
            return remember(key,failed(old,satellite,"GOES GLM unavailable",now));
        } finally {
            synchronized(CACHE){LOADING.remove(key);}
        }
    }

    private static List<GlmDecoder.Flash> merge(Snapshot old,List<GlmDecoder.Flash> decoded,DesignContext.Place place,long now){
        List<GlmDecoder.Flash> out=new ArrayList<>();Set<String> ids=new LinkedHashSet<>();
        if(old!=null)for(GlmDecoder.Flash f:old.flashes)if(keep(f,place,now)&&ids.add(f.key()))out.add(f);
        for(GlmDecoder.Flash f:decoded)if(keep(f,place,now)&&ids.add(f.key()))out.add(f);
        out.sort(Comparator.comparingLong(f->f.observedAt));
        while(out.size()>MAX_FLASHES)out.remove(0);
        return Collections.unmodifiableList(out);
    }

    /** The radar map window: the same ±4° / ±3° the canvas draws, so the count matches the markers. */
    private static boolean keep(GlmDecoder.Flash f,DesignContext.Place p,long now){
        return f.observedAt<=now+5_000L&&now-f.observedAt<=MAX_AGE
                &&Math.abs(f.latitude-p.latitude)<=3&&Math.abs(f.longitude-p.longitude)<=4;
    }

    private static Snapshot failed(Snapshot old,String satellite,String why,long now){
        return old==null?new Snapshot(Collections.emptyList(),satellite,"unavailable",why,now,0)
                :new Snapshot(old.flashes,satellite,old.flashes.isEmpty()?"unavailable":"stale",why,now,old.newest);
    }

    private static Snapshot remember(String key,Snapshot s){
        synchronized(CACHE){
            CACHE.remove(key);CACHE.put(key,s);
            if(CACHE.size()>4)CACHE.remove(CACHE.keySet().iterator().next());
        }
        return s;
    }

    /** Android's Charset overload is API 33+; the named overload exists on every supported TV. */
    private static String enc(String value) {
        try {
            return URLEncoder.encode(value, "UTF-8");
        } catch (java.io.UnsupportedEncodingException impossible) {
            throw new AssertionError(impossible);
        }
    }
}
