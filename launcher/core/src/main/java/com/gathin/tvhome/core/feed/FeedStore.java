package com.gathin.tvhome.core.feed;

import java.util.HashMap;
import java.util.Map;

/** Process-wide source identity and last-good state, independent of a widget or surface lifecycle. */
public final class FeedStore {
    private final Map<String, Feed> feeds=new HashMap<>();
    public synchronized Feed feed(String url) {return feeds.computeIfAbsent(url,k->new Feed());}
    public synchronized void forget(String url) {feeds.remove(url);}
    public static final class Snapshot {
        public final String body,error;
        public final long checkedAt,attemptedAt;
        public Snapshot(String body,long checkedAt,long attemptedAt,String error) {
            this.body=body;this.checkedAt=checkedAt;this.attemptedAt=attemptedAt;this.error=error;
        }
        public String state(long now,long interval) {
            if (body==null) return "unavailable";
            return error!=null || checkedAt<=0 || checkedAt>now || now-checkedAt>=interval?"stale":"fresh";
        }
    }
    public static final class Feed {
        private String body,error;
        private long checkedAt,attemptedAt;
        private boolean pending;
        public synchronized Snapshot snapshot() {return new Snapshot(body,checkedAt,attemptedAt,error);}
        public synchronized void seed(String cached,long at) {
            if (cached!=null && at>checkedAt) {body=cached;checkedAt=at;attemptedAt=Math.max(attemptedAt,at);}
        }
        public synchronized long nextAt(long interval) {
            long last=attemptedAt>0?attemptedAt:checkedAt;return last==0?0:last+Math.max(1000,interval);
        }
        public synchronized boolean begin(long now,long interval) {
            if (pending) return false;
            long last=attemptedAt>0?attemptedAt:checkedAt;
            if(now>=last && now<nextAt(interval))return false;
            pending=true;attemptedAt=now;return true;
        }
        public synchronized void success(String value,long at) {
            if (value==null) throw new IllegalArgumentException("Successful feed needs a body");
            body=value;checkedAt=at;attemptedAt=at;error=null;pending=false;
        }
        public synchronized void failure(String message,long at) {
            error=message==null?"unavailable":message;attemptedAt=at;pending=false;
        }
    }
}
