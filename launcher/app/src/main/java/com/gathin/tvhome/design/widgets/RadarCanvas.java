package com.gathin.tvhome.design.widgets;

import android.graphics.*;
import com.gathin.tvhome.R;
import com.gathin.tvhome.design.DesignContext;
import java.time.*;
import java.util.Locale;

/** Draws actual georeferenced NEXRAD scans, GOES GLM flash centroids and independently timed NOAA density. */
final class RadarCanvas {
    private static Bitmap reflLegend,velocityLegend;
    static String clock(DesignContext ctx,long time){
        LocalTime t=Instant.ofEpochMilli(time).atZone(ZoneId.systemDefault()).toLocalTime();
        boolean h=ClockText.is24(ctx.clockFormat());return ClockText.time(t,h)+(h?"":" "+ClockText.meridiem(t,Locale.getDefault()));
    }
    static void draw(Canvas c,float w,float h,DesignContext ctx,DesignContext.Place place,RadarData.Snapshot data,RadarAux aux,GlmEvents.Snapshot lightning,GlmGate.Event flash,int frame,boolean detail,boolean playing,int ink,int muted,int accent) {
        Paint p=new Paint(Paint.ANTI_ALIAS_FLAG|Paint.FILTER_BITMAP_FLAG); float u=ctx.scale();
        float text=Math.max(12*u,Math.min(detail?22*u:16*u,h*.065f));
        p.setColor(0xff0b141e);c.drawRect(0,0,w,h,p);
        float header=detail?text*1.9f:text*1.6f, footer=detail?text*3.7f:text*1.7f;
        float availableW=Math.max(1,w),availableH=Math.max(1,h-header-footer),mw=Math.min(availableW,availableH*4f/3f),mh=mw*3f/4f;
        RectF map=new RectF((w-mw)/2,header,(w+mw)/2,header+mh);
        p.setColor(0xff101e2b);c.drawRect(map,p);
        if(place!=null){
            double west=place.longitude-4,east=place.longitude+4,north=place.latitude+3,south=place.latitude-3;
            int save=c.save();c.clipRect(map);
            p.setColor(0xff253544);p.setStrokeWidth(Math.max(1,u));p.setStyle(Paint.Style.STROKE);
            for(int i=0;i<=4;i++){float x=map.left+mw*i/4;c.drawLine(x,map.top,x,map.bottom,p);float y=map.top+mh*i/4;c.drawLine(map.left,y,map.right,y,p);}
            for(float[] ring:GeoMap.coastline()) {Path path=new Path();for(int i=0;i<ring.length;i+=2){float x=map.left+(float)((ring[i]-west)/8)*mw;float y=map.top+(float)((north-ring[i+1])/6)*mh;if(i==0)path.moveTo(x,y);else path.lineTo(x,y);} c.drawPath(path,p);}
            p.setStyle(Paint.Style.FILL);
            if(data!=null&&!data.frames.isEmpty()){
                int selected=Math.max(0,Math.min(frame,data.frames.size()-1)); RadarData.Frame f=data.frames.get(selected);
                float left=map.left+(float)((data.west-data.stepX/2-west)/8)*mw;
                float right=map.left+(float)((data.west+data.stepX*999.5-west)/8)*mw;
                float top=map.top+(float)((north-(data.north-data.stepY/2))/6)*mh;
                float bottom=map.top+(float)((north-(data.north+data.stepY*999.5))/6)*mh;
                p.setColor(Color.WHITE); c.drawBitmap(f.image,null,new RectF(left,top,right,bottom),p);
                if(aux!=null && aux.lightning!=null && "fresh".equals(aux.lightningState) && selected==data.frames.size()-1 && "reflectivity".equals(data.mode)){
                    p.setAlpha(200);c.drawBitmap(aux.lightning,null,map,p);p.setAlpha(255);
                }
                if(lightning!=null && !lightning.flashes.isEmpty() && selected==data.frames.size()-1 && "reflectivity".equals(data.mode))
                    strikes(c,map,west,north,u,lightning,flash,detail);
                float sx=map.left+(float)((data.stationLon-west)/8)*mw,sy=map.top+(float)((north-data.stationLat)/6)*mh;
                p.setColor(0xff90a4b4);c.drawCircle(sx,sy,Math.max(2,u*3),p);
            }
            if(aux!=null && aux.boundaries!=null){p.setColor(Color.WHITE);p.setAlpha(135);c.drawBitmap(aux.boundaries,null,map,p);p.setAlpha(255);}
            p.setColor(accent);float cx=map.centerX(),cy=map.centerY();c.drawCircle(cx,cy,Math.max(3,u*4),p);p.setStyle(Paint.Style.STROKE);p.setStrokeWidth(Math.max(1,u));c.drawCircle(cx,cy,Math.max(7,u*8),p);p.setStyle(Paint.Style.FILL);
            c.restoreToCount(save);
        }
        p.setTypeface(Typeface.create("sans-serif-condensed",Typeface.BOLD));p.setTextSize(text);p.setColor(ink);
        String mode=data!=null && "velocity".equals(data.mode)
                ?"MEASURED RADIAL VELOCITY · IEM NEXRAD":"REFLECTIVITY";
        c.drawText(fit(p,mode,Math.max(1,w-12*u)),Math.max(2,u*6),text*1.1f,p);
        p.setTypeface(Typeface.create("sans-serif-condensed",Typeface.NORMAL));p.setTextSize(text*.78f);p.setColor(muted);
        float maxW=Math.max(1,w-12*u);
        if(data==null || data.frames.isEmpty()){
            p.setColor(ink);p.setTextSize(text);String msg=data==null?"Loading radar…":data.error;c.drawText(fit(p,msg==null?"Radar unavailable":msg,maxW),map.left+8*u,map.centerY(),p);
        } else {
            int i=Math.max(0,Math.min(frame,data.frames.size()-1)); RadarData.Frame f=data.frames.get(i);long now=System.currentTimeMillis();
            String state=data.stale(now)?"STALE · ":"";
            String line=state+data.station+" · "+clock(ctx,f.time)+" · NOAA / IEM";
            c.drawText(fit(p,line,maxW),Math.max(2,u*6),Math.min(h-text*.3f,map.bottom+text*1.05f),p);
            if(detail){
                if(reflLegend==null)reflLegend=BitmapFactory.decodeResource(ctx.android().getResources(),R.drawable.radar_reflectivity_legend);
                if(velocityLegend==null)velocityLegend=BitmapFactory.decodeResource(ctx.android().getResources(),R.drawable.radar_velocity_legend);
                Bitmap legend="velocity".equals(data.mode)?velocityLegend:reflLegend;
                if(legend!=null){float lh=Math.min(map.height()*.55f,180*u),lw=lh*legend.getWidth()/legend.getHeight(); p.setColor(Color.WHITE);c.drawBitmap(legend,null,new RectF(map.right-lw-7*u,map.top+8*u,map.right-7*u,map.top+8*u+lh),p);}
                p.setColor(muted);p.setTextSize(text*.72f);
                String light=aux==null||aux.lightning==null?"Lightning density unavailable":"Lightning density · "+clock(ctx,aux.lightningTime)+" · "+aux.lightningState+(i==data.frames.size()-1?"":" · latest scan only");
                boolean recent=flash!=null&&now>=flash.observedAt&&now-flash.observedAt<=GlmEvents.MAX_AGE&&place!=null
                        &&Math.abs(flash.latitude-place.latitude)<=3&&Math.abs(flash.longitude-place.longitude)<=4;
                String strike=recent?"Last strike ~"+Math.max(1,Math.round(flash.miles))+" mi · "+age(now-flash.observedAt)
                        :lightning==null?"Individual strikes unavailable"
                        :!lightning.flashes.isEmpty()?lightning.flashes.size()+" individual strikes · "+("fresh".equals(lightning.state)?"last 2 min":"stale")
                        :lightning.error!=null?lightning.error:"No individual strikes · last 2 min";
                String warning=aux==null || "unavailable".equals(aux.alertState)?"NWS alerts unavailable":aux.alert!=null?aux.alert+("stale".equals(aux.alertState)?" · STALE":""):"NWS alerts: none"+("stale".equals(aux.alertState)?" · STALE":"");
                c.drawText(fit(p,light,maxW),6*u,Math.min(h-text*.9f,map.bottom+text*1.85f),p);
                c.drawText(fit(p,strike,maxW),6*u,Math.min(h-text*.1f,map.bottom+text*2.55f),p);
                c.drawText(fit(p,warning,maxW),6*u,Math.min(h-text*.1f,map.bottom+text*3.25f),p);
                String hint="MENU MODE   ←→ SCAN   OK "+(playing?"PAUSE":"PLAY");
                if(p.measureText(hint)+p.measureText(mode)*1.4f>maxW)hint="OK "+(playing?"PAUSE":"PLAY");
                p.setTextAlign(Paint.Align.RIGHT);c.drawText(hint,w-6*u,text*1.1f,p);p.setTextAlign(Paint.Align.LEFT);
            }
        }
    }
    private static String age(long ms){
        if(ms<60_000L)return "just now";
        long m=Math.max(1,Math.round(ms/60_000.0));
        return m+" min ago";
    }
    /** Trims a line to the card width with an ellipsis; NWS alert text and errors can be long. */
    private static String fit(Paint p,String s,float maxW){
        if(s==null||p.measureText(s)<=maxW)return s;
        float ell=p.measureText("…");int n=s.length();
        while(n>0&&p.measureText(s,0,n)+ell>maxW)n--;
        return s.substring(0,Math.max(1,n)).trim()+"…";
    }
    /** Real GLM centroids for the last two minutes, plus the latest accepted distance tag. */
    private static void strikes(Canvas c,RectF map,double west,double north,float u,GlmEvents.Snapshot lightning,GlmGate.Event flash,boolean detail){
        long now=System.currentTimeMillis();Paint q=new Paint(Paint.ANTI_ALIAS_FLAG);float r=Math.max(2f,u*2.6f);
        for(GlmDecoder.Flash f:lightning.flashes){
            long age=now-f.observedAt;
            if(age<0||age>GlmEvents.MAX_AGE)continue;
            float x=map.left+(float)((f.longitude-west)/8)*map.width(),y=map.top+(float)((north-f.latitude)/6)*map.height();
            if(x<map.left||x>map.right||y<map.top||y>map.bottom)continue;
            int alpha=(int)(255*Math.max(.28,1-age/(float)GlmEvents.MAX_AGE));
            q.setStyle(Paint.Style.FILL);q.setColor(0xffffd166);q.setAlpha(alpha);c.drawCircle(x,y,r,q);
            q.setStyle(Paint.Style.STROKE);q.setStrokeWidth(Math.max(1f,u));q.setAlpha(alpha/2);c.drawCircle(x,y,r*2.2f,q);
        }
        if(flash==null||now-flash.seenAt>20_000L||now<flash.observedAt||now-flash.observedAt>GlmEvents.MAX_AGE)return;
        float x=map.left+(float)((flash.longitude-west)/8)*map.width(),y=map.top+(float)((north-flash.latitude)/6)*map.height();
        if(x<map.left||x>map.right||y<map.top||y>map.bottom)return;
        q.setStyle(Paint.Style.FILL);q.setColor(0xffffd166);q.setAlpha(255);c.drawCircle(x,y,Math.max(2f,u*2.2f),q);
        float ts=Math.max(11*u,Math.min(detail?18*u:14*u,map.height()*.06f));
        String label="~"+Math.max(1,Math.round(flash.miles))+" mi";
        q.setTypeface(Typeface.create("sans-serif-condensed",Typeface.BOLD));q.setTextSize(ts);
        float tw=q.measureText(label)+ts*1.1f,th=ts*1.65f;
        float left=Math.max(map.left+3*u,Math.min(x+8*u,map.right-tw-3*u));
        float top=Math.max(map.top+3*u,y-th-7*u);
        RectF pill=new RectF(left,top,left+tw,top+th);
        q.setColor(0xcc0b141e);c.drawRoundRect(pill,th/2,th/2,q);
        q.setColor(0xffffd166);float bx=left+ts*.55f;c.drawCircle(bx,top+th/2,ts*.22f,q);
        q.setColor(Color.WHITE);c.drawText(label,bx+ts*.45f,top+th*.72f,q);
        q.setStyle(Paint.Style.STROKE);q.setStrokeWidth(Math.max(1f,u));q.setColor(0x99ffd166);
        c.drawLine(x,y,x<left?left:left+tw,top+th,q);q.setStyle(Paint.Style.FILL);
    }
}
