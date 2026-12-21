package com.gathin.tvhome.design.widgets;

import android.graphics.Bitmap;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.core.feed.FeedStore;
import com.google.gson.*;
import org.xmlpull.v1.XmlPullParser;
import org.xmlpull.v1.XmlPullParserFactory;
import java.io.StringReader;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.time.Instant;
import java.util.Locale;

/** Current NOAA lightning density and NWS alerts, separately timestamped from radar scans. */
final class RadarAux {
    private static RadarAux cached; private static String cacheKey; private static long checked;
    final Bitmap boundaries; final Bitmap lightning; final long lightningTime; final String lightningState,alertState,alert;
    RadarAux(Bitmap boundaries,Bitmap b,long time,String ls,String as,String a){this.boundaries=boundaries;lightning=b;lightningTime=time;lightningState=ls;alertState=as;alert=a;}
    static synchronized RadarAux load(DesignContext ctx,DesignContext.Place p,long now){
        if(p==null)return new RadarAux(null,null,0,"unavailable","unavailable",null);
        String key=String.format(Locale.US,"%.3f,%.3f",p.latitude,p.longitude);
        if(cached!=null && key.equals(cacheKey) && now>=checked && now-checked<240_000)return cached;
        Bitmap boundaries=null,b=null;long time=0;String ls="unavailable",as="unavailable",alert=null;
        try {
            String bounds=String.format(Locale.US,"%.5f,%.5f,%.5f,%.5f",p.longitude-4,p.latitude-3,p.longitude+4,p.latitude+3);
            String url="https://mapservices.weather.noaa.gov/static/rest/services/nws_reference_maps/nws_reference_map/MapServer/export?bbox="+bounds+"&bboxSR=4326&imageSR=4326&size=800%2C600&format=png32&transparent=true&layers=show%3A2%2C3&f=image";
            boundaries=ctx.fetchBitmap(url,800,"radar-boundaries:"+key);
        }catch(Exception ignored){}
        try {
            String cap="https://nowcoast.noaa.gov/geoserver/observations/lightning_detection/ows?service=WMS&request=GetCapabilities&version=1.1.1";
            FeedStore.Snapshot meta=ctx.fetchFeed(cap,240_000,"radar-lightning-cap",x->x!=null && x.contains("ldn_lightning_strike_density"));
            if(meta.body!=null) {
                XmlPullParserFactory factory=XmlPullParserFactory.newInstance();factory.setNamespaceAware(true);
                XmlPullParser parser=factory.newPullParser();parser.setFeature("http://xmlpull.org/v1/doc/features.html#process-docdecl",false);parser.setInput(new StringReader(meta.body));
                for(int event=parser.getEventType();event!=XmlPullParser.END_DOCUMENT;event=parser.next()){
                    if(event==XmlPullParser.START_TAG && ("Dimension".equals(parser.getName()) || "Extent".equals(parser.getName())) && "time".equals(parser.getAttributeValue(null,"name"))){
                        String value=parser.getAttributeValue(null,"default");if(value!=null){time=Instant.parse(value).toEpochMilli();break;}
                    }
                }
                if(time>0 && time<=now && now-time<45*60_000L) {
                    String bounds=String.format(Locale.US,"%.5f,%.5f,%.5f,%.5f",p.longitude-4,p.latitude-3,p.longitude+4,p.latitude+3);
                    String url="https://nowcoast.noaa.gov/geoserver/observations/lightning_detection/ows?service=WMS&version=1.1.1&request=GetMap&layers=ldn_lightning_strike_density&styles=&srs=EPSG%3A4326&bbox="+bounds+"&width=800&height=600&format=image%2Fpng&transparent=true&time="+enc(Instant.ofEpochMilli(time).toString());
                    b=ctx.fetchBitmap(url,800,"radar-lightning:"+url); if(b!=null)ls="fresh".equals(meta.state(now,240_000))&&now-time<=30*60_000L?"fresh":"stale";
                }
            }
        }catch(Exception ignored){}
        try {
            String url=String.format(Locale.US,"https://api.weather.gov/alerts/active?point=%.4f,%.4f",p.latitude,p.longitude);
            FeedStore.Snapshot data=ctx.fetchFeed(url,240_000,"radar-alerts:"+key,x->x!=null && x.contains("\"features\""));
            if(data.body!=null){ as=data.state(now,240_000);JsonArray f=JsonParser.parseString(data.body).getAsJsonObject().getAsJsonArray("features");
                for(JsonElement e:f){JsonObject props=e.getAsJsonObject().getAsJsonObject("properties");String expires=props.has("expires")&&!props.get("expires").isJsonNull()?props.get("expires").getAsString():"";
                    if(!expires.isEmpty() && Instant.parse(expires).toEpochMilli()<now)continue;
                    if(props.has("event")&&!props.get("event").isJsonNull()){alert=props.get("event").getAsString();break;}}
            }
        }catch(Exception ignored){}
        checked=now;cacheKey=key;return cached=new RadarAux(boundaries,b,time,ls,as,alert);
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
