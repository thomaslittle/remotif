package com.gathin.tvhome.design.widgets;

import android.graphics.Bitmap;
import com.gathin.tvhome.design.DesignContext;
import com.google.gson.*;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.time.Instant;
import java.time.OffsetDateTime;
import java.time.ZoneOffset;
import java.time.format.DateTimeFormatter;
import java.util.*;

/** IEM single-site NEXRAD scans, shared between card and detail. Worker thread only. */
final class RadarData {
    static final long INTERVAL=240_000L, STALE=20*60_000L;
    private static final String BASE="https://mesonet.agron.iastate.edu";
    private static final DateTimeFormatter QUERY=DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm'Z'",Locale.US).withZone(ZoneOffset.UTC);
    private static final DateTimeFormatter DAY=DateTimeFormatter.ofPattern("yyyy/MM/dd",Locale.US).withZone(ZoneOffset.UTC);
    private static final DateTimeFormatter ID=DateTimeFormatter.ofPattern("yyyyMMddHHmm",Locale.US).withZone(ZoneOffset.UTC);
    private static final Map<String, Snapshot> CACHE=new LinkedHashMap<>();
    static final class Frame { final long time; final Bitmap image; Frame(long t,Bitmap b){time=t;image=b;} }
    static final class Snapshot {
        final String station, mode, error; final double stationLat,stationLon; final List<Frame> frames;
        final double west,north,stepX,stepY; final long checkedAt;
        Snapshot(String station,String mode,String error,double lat,double lon,List<Frame> frames,double west,double north,double dx,double dy,long checkedAt){
            this.station=station;this.mode=mode;this.error=error;this.stationLat=lat;this.stationLon=lon;this.frames=frames;this.west=west;this.north=north;this.stepX=dx;this.stepY=dy;this.checkedAt=checkedAt;
        }
        boolean stale(long now){ return error!=null || frames.isEmpty() || now-frames.get(frames.size()-1).time>STALE || now<frames.get(frames.size()-1).time; }
    }
    static String nearest(String json,double lat,double lon) {
        try {
            JsonArray list=JsonParser.parseString(json).getAsJsonObject().getAsJsonArray("radars");
            String best=null; double distance=250.0;
            for(JsonElement item:list) { JsonObject o=item.getAsJsonObject();
                if(!"NEXRAD".equals(o.get("type").getAsString())) continue;
                String id=o.get("id").getAsString(); if(!id.matches("[A-Z0-9]{3}")) continue;
                double d=distance(lat,lon,o.get("lat").getAsDouble(),o.get("lon").getAsDouble());
                if(d<distance){distance=d;best=id;}
            }
            return best;
        } catch(RuntimeException e){return null;}
    }
    private static double distance(double a,double b,double c,double d) {
        double x=Math.toRadians(c-a),y=Math.toRadians(d-b);
        double q=Math.sin(x/2)*Math.sin(x/2)+Math.cos(Math.toRadians(a))*Math.cos(Math.toRadians(c))*Math.sin(y/2)*Math.sin(y/2);
        return 12742*Math.asin(Math.min(1,Math.sqrt(q)));
    }
    static boolean hasProduct(String json,String product) {
        try { for(JsonElement e:JsonParser.parseString(json).getAsJsonObject().getAsJsonArray("products"))
            if(product.equals(e.getAsJsonObject().get("id").getAsString())) return true;
        }catch(RuntimeException ignored){} return false;
    }
    static List<Long> scans(String json,long now) {
        List<Long> out=new ArrayList<>();
        try { for(JsonElement e:JsonParser.parseString(json).getAsJsonObject().getAsJsonArray("scans")) {
            long t=OffsetDateTime.parse(e.getAsJsonObject().get("ts").getAsString()).toInstant().toEpochMilli();
            if(t<=now && t>=now-120*60_000L && !out.contains(t)) out.add(t);
        }}catch(RuntimeException ignored){} Collections.sort(out); return out;
    }
    private static String enc(String v){try{return URLEncoder.encode(v,"UTF-8");}catch(java.io.UnsupportedEncodingException impossible){throw new AssertionError(impossible);}}
    private static String queryTime(long time){return QUERY.format(Instant.ofEpochMilli(time));}
    private static String get(DesignContext c,String url,long age){return c.fetch(url,age,"radar:"+url);}
    private static Snapshot empty(String mode,String why,long now){return new Snapshot("",mode,why,0,0,Collections.emptyList(),0,0,0,0,now);}
    static synchronized Snapshot load(DesignContext ctx, DesignContext.Place place,String mode,long now) {
        if(place==null || !Double.isFinite(place.latitude)||!Double.isFinite(place.longitude)||Math.abs(place.latitude)>90||Math.abs(place.longitude)>180)
            return empty(mode,"Set a location to view radar",now);
        String key=String.format(Locale.US,"%.3f,%.3f:%s",place.latitude,place.longitude,mode);
        Snapshot hit=CACHE.get(key); if(hit!=null && now>=hit.checkedAt && now-hit.checkedAt<INTERVAL)return hit;
        try {
            String available=get(ctx,BASE+"/json/radar.py?operation=available&lat="+place.latitude+"&lon="+place.longitude+"&start="+enc(queryTime(now)),INTERVAL);
            String station=nearest(available,place.latitude,place.longitude);
            if(station==null)return remember(key,failed(hit,mode,"No nearby NEXRAD station",now));
            JsonArray stations=JsonParser.parseString(available).getAsJsonObject().getAsJsonArray("radars"); double slat=0,slon=0;
            for(JsonElement e:stations){JsonObject o=e.getAsJsonObject(); if(station.equals(o.get("id").getAsString())){slat=o.get("lat").getAsDouble();slon=o.get("lon").getAsDouble();break;}}
            String product="velocity".equals(mode)?"N0S":"N0B";
            String products=get(ctx,BASE+"/json/radar.py?operation=products&radar="+station+"&start="+enc(queryTime(now)),INTERVAL);
            if(!hasProduct(products,product))return remember(key,failed(hit,mode,"This station has no "+("velocity".equals(mode)?"measured radial velocity":"reflectivity"),now));
            String list=get(ctx,BASE+"/json/radar.py?operation=list&radar="+station+"&product="+product+"&start="+enc(queryTime(now-120*60_000L))+"&end="+enc(queryTime(now)),INTERVAL);
            List<Long> times=scans(list,now); if(times.isEmpty())return remember(key,failed(hit,mode,"No recent scans",now));
            List<Long> chosen=new ArrayList<>(); long last=Long.MIN_VALUE;
            for(long t:times) if(last==Long.MIN_VALUE || t-last>=20*60_000L){chosen.add(t);last=t;}
            long latest=times.get(times.size()-1); if(chosen.get(chosen.size()-1)!=latest) chosen.add(latest);
            while(chosen.size()>7)chosen.remove(0);
            String root=BASE+"/archive/data/"+DAY.format(Instant.ofEpochMilli(latest))+"/GIS/ridge/"+station+"/"+product+"/"+station+"_"+product+"_"+ID.format(Instant.ofEpochMilli(latest));
            String[] world=get(ctx,root+".wld",24*3_600_000L).trim().split("\\s+");
            if(world.length!=6)throw new IllegalArgumentException("bad georeferencing");
            double dx=Double.parseDouble(world[0]),dy=Double.parseDouble(world[3]),west=Double.parseDouble(world[4]),north=Double.parseDouble(world[5]);
            if(dx<=0 || dx>0.1 || dy>=0 || dy<-.1 || Math.abs(west)>180 || Math.abs(north)>90 || Double.parseDouble(world[1])!=0 || Double.parseDouble(world[2])!=0)throw new IllegalArgumentException("bad georeferencing");
            List<Frame> frames=new ArrayList<>();
            for(long t:chosen) {
                String u=BASE+"/archive/data/"+DAY.format(Instant.ofEpochMilli(t))+"/GIS/ridge/"+station+"/"+product+"/"+station+"_"+product+"_"+ID.format(Instant.ofEpochMilli(t))+".png";
                Bitmap bitmap=ctx.fetchBitmap(u,1024,"radar:"+u);
                if(bitmap!=null && bitmap.getWidth()==1000 && bitmap.getHeight()==1000)frames.add(new Frame(t,bitmap));
            }
            if(frames.isEmpty())return remember(key,failed(hit,mode,"Radar imagery unavailable",now));
            return remember(key,new Snapshot(station,mode,null,slat,slon,frames,west,north,dx,dy,now));
        }catch(Exception e){
            if(hit!=null && !hit.frames.isEmpty()) return remember(key,new Snapshot(hit.station,mode,"Refresh failed",hit.stationLat,hit.stationLon,hit.frames,hit.west,hit.north,hit.stepX,hit.stepY,now));
            return remember(key,empty(mode,"Radar unavailable",now));
        }
    }
    private static Snapshot failed(Snapshot old,String mode,String why,long now){return old!=null && !old.frames.isEmpty()?new Snapshot(old.station,mode,why,old.stationLat,old.stationLon,old.frames,old.west,old.north,old.stepX,old.stepY,now):empty(mode,why,now);}
    private static Snapshot remember(String key,Snapshot s){ if(!CACHE.containsKey(key) && CACHE.size()>=2)CACHE.remove(CACHE.keySet().iterator().next());CACHE.put(key,s);return s; }
}
