package com.gathin.tvhome.design.widgets;

import io.jhdf.HdfFile;
import io.jhdf.api.Dataset;
import java.time.LocalDateTime;
import java.time.ZoneOffset;
import java.time.format.DateTimeFormatter;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;

/** Parses actual GOES GLM-L2 flash centroids; raw files are bounded before this decoder. */
final class GlmDecoder {
    static final int MAX_BYTES=2*1024*1024, MAX_FLASHES=25_000;
    static final class Flash {
        final int id; final double latitude,longitude; final long observedAt;
        Flash(int id,double lat,double lon,long time){this.id=id;latitude=lat;longitude=lon;observedAt=time;}
        /** Identity across overlapping frames: flash ids restart per file, centroids do not repeat. */
        String key(){return observedAt+":"+Math.round(latitude*1e4)+":"+Math.round(longitude*1e4);}
    }
    /**
     * Good-quality flash centroids, empty when the frame is valid but has none, or null when the
     * bytes are not a readable GLM-L2-LCFA frame: a corrupt or changed product must not read as
     * "no lightning".
     */
    static List<Flash> decode(byte[] bytes) {
        if(bytes==null||bytes.length==0||bytes.length>MAX_BYTES)return null;
        try(HdfFile file=HdfFile.fromBytes(bytes)) {
            Dataset lat=dataset(file,"flash_lat"),lon=dataset(file,"flash_lon"),ids=dataset(file,"flash_id"),quality=dataset(file,"flash_quality_flag"),times=dataset(file,"flash_time_offset_of_first_event");
            if(lat==null||lon==null||ids==null||quality==null||times==null)return null;
            int n=(int)lat.getSize();
            if(n>MAX_FLASHES||lon.getSize()!=n||ids.getSize()!=n||quality.getSize()!=n||times.getSize()!=n)return null;
            if(n==0)return Collections.emptyList();
            float[] ys=(float[])lat.getDataFlat(),xs=(float[])lon.getDataFlat();
            short[] ident=(short[])ids.getDataFlat(),q=(short[])quality.getDataFlat(),offset=(short[])times.getDataFlat();
            if(ys.length!=n||xs.length!=n||ident.length!=n||q.length!=n||offset.length!=n)return null;
            String units=(String)times.getAttribute("units").getData();
            if(units==null||!units.startsWith("seconds since "))return null;
            DateTimeFormatter fmt=DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm:ss.SSS",Locale.US);
            long base=LocalDateTime.parse(units.substring(14),fmt).toInstant(ZoneOffset.UTC).toEpochMilli();
            float[] scale=(float[])times.getAttribute("scale_factor").getData(),add=(float[])times.getAttribute("add_offset").getData();
            if(scale.length!=1||add.length!=1||!Float.isFinite(scale[0])||scale[0]<=0||scale[0]>1||!Float.isFinite(add[0])||Math.abs(add[0])>60)return null;
            List<Flash> out=new ArrayList<>();
            for(int i=0;i<n;i++) {
                int raw=offset[i]&0xffff;
                if(q[i]!=0||raw==0xffff||!Float.isFinite(ys[i])||!Float.isFinite(xs[i])||Math.abs(ys[i])>90||Math.abs(xs[i])>180)continue;
                long at=base+Math.round((raw*scale[0]+add[0])*1000.0);
                if(at<base-60_000L||at>base+60_000L)continue;
                out.add(new Flash(ident[i]&0xffff,ys[i],xs[i],at));
            }
            return out;
        } catch(Exception | LinkageError e){return null;}
    }
    private static Dataset dataset(HdfFile f,String name) {
        Dataset d=f.getDatasetByPath(name);
        return d==null||d.getSize()>MAX_FLASHES||d.getSizeInBytes()>MAX_FLASHES*8L?null:d;
    }
}
