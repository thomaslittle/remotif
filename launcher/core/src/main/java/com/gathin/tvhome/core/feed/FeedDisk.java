package com.gathin.tvhome.core.feed;

import com.google.gson.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.MessageDigest;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.LongSupplier;
import java.util.function.Predicate;

/** Atomic URL-bound payload/ETag/check-time cache. A failed or invalid reply never changes last-good data. */
public final class FeedDisk {
    public interface Fetcher {Reply get(String url,String etag);}
    public static final class Reply {
        public final byte[] body;public final boolean notModified;public final String etag;
        public Reply(byte[] body,boolean notModified,String etag){this.body=body;this.notModified=notModified;this.etag=etag;}
    }
    private final File dir;private final Fetcher fetch;private final LongSupplier clock;
    private final ConcurrentHashMap<String,Object> locks=new ConcurrentHashMap<>();
    public FeedDisk(File dir,Fetcher fetch,LongSupplier clock){this.dir=dir;this.fetch=fetch;this.clock=clock;}
    private File file(String url){dir.mkdirs();return new File(dir,"feed-"+hash(url)+".json");}
    private Object lock(File f){return locks.computeIfAbsent(f.getPath(),k->new Object());}
    private record Cached(FeedStore.Snapshot snapshot,String etag) {}
    private Cached empty(){return new Cached(new FeedStore.Snapshot(null,0,0,null),null);}
    private Cached load(String url,String key,File file) {
        if(file.isFile())try {
            JsonObject o=JsonParser.parseString(new String(Files.readAllBytes(file.toPath()),StandardCharsets.UTF_8)).getAsJsonObject();
            if(o.get("version").getAsInt()!=1 || !url.equals(o.get("url").getAsString()))return empty();
            return new Cached(new FeedStore.Snapshot(o.get("body").getAsString(),o.get("checkedAt").getAsLong(),0,null),
                    o.has("etag")?o.get("etag").getAsString():null);
        } catch(Exception invalid){return empty();}
        // Preserve provably URL-bound existing cache data offline. Plain reusable keys have no such proof.
        if(key!=null && key.matches("[A-Za-z0-9._-]{1,80}"))return empty();
        File old=new File(dir,"h-"+hash((key==null?"":key)+"|"+url));
        if(old.isFile())try {
            String body=new String(Files.readAllBytes(old.toPath()),StandardCharsets.UTF_8);File tag=new File(dir,old.getName()+".etag");
            return new Cached(new FeedStore.Snapshot(body,old.lastModified(),0,null),tag.isFile()?new String(Files.readAllBytes(tag.toPath()),StandardCharsets.UTF_8):null);
        }catch(IOException ignored){}
        return empty();
    }
    public FeedStore.Snapshot read(String url,String key){File f=file(url);synchronized(lock(f)){return load(url,key,f).snapshot;}}
    public FeedStore.Snapshot refresh(String url,String key,Predicate<String> valid){return refresh(url,key,valid,0);}
    public FeedStore.Snapshot refresh(String url,String key,Predicate<String> valid,long maxAge) {
        File f=file(url);synchronized(lock(f)) {
            Cached old=load(url,key,f);long now=clock.getAsLong();
            if(old.snapshot.body!=null) {
                boolean usable=false;try{usable=valid.test(old.snapshot.body);}catch(RuntimeException ignored){}
                if(!usable)old=empty();
            }
            try {if(maxAge>0 && "fresh".equals(old.snapshot.state(now,maxAge)) && valid.test(old.snapshot.body))return old.snapshot;}catch(RuntimeException ignored){}
            Reply answer;try {answer=fetch.get(url,old.etag);}catch(RuntimeException failed){answer=null;}
            String body=answer==null?null:answer.notModified?old.snapshot.body:answer.body==null?null:new String(answer.body,StandardCharsets.UTF_8);
            boolean usable=false;try {usable=body!=null && valid.test(body);}catch(RuntimeException ignored){}
            now=clock.getAsLong();
            if(!usable)return new FeedStore.Snapshot(old.snapshot.body,old.snapshot.checkedAt,now,answer==null?"Network request failed":"Source returned invalid data");
            JsonObject o=new JsonObject();o.addProperty("version",1);o.addProperty("url",url);o.addProperty("body",body);o.addProperty("checkedAt",now);
            String etag=answer.notModified?old.etag:answer.etag;if(etag!=null)o.addProperty("etag",etag);
            File tmp=null;
            try {tmp=File.createTempFile("feed-",".tmp",dir);Files.write(tmp.toPath(),o.toString().getBytes(StandardCharsets.UTF_8));if(!tmp.renameTo(f))tmp.delete();}
            catch(IOException error){if(tmp!=null)tmp.delete();}
            return new FeedStore.Snapshot(body,now,now,null);
        }
    }
    private static String hash(String value) {
        try {byte[] digest=MessageDigest.getInstance("SHA-256").digest(value.getBytes(StandardCharsets.UTF_8));StringBuilder s=new StringBuilder();for(int i=0;i<12;i++)s.append(String.format("%02x",digest[i]));return s.toString();}
        catch(java.security.NoSuchAlgorithmException impossible){throw new IllegalStateException(impossible);}
    }
}
