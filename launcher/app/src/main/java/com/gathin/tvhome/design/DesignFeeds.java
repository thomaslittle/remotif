package com.gathin.tvhome.design;

import android.content.Context;
import android.os.Handler;
import android.os.Looper;
import com.gathin.tvhome.core.feed.FeedStore;
import java.util.*;
import java.util.concurrent.*;
import java.util.function.*;

/** One active poll per exact URL, shared across Home, dream and widgets; never owns a TV setting. */
final class DesignFeeds {
    private static DesignFeeds instance;
    static synchronized DesignFeeds get(Context context) {
        if(instance==null) instance=new DesignFeeds(DesignNet.get(context));return instance;
    }
    private final DesignNet net;
    private final Handler main=new Handler(Looper.getMainLooper());
    private final ExecutorService io=Executors.newFixedThreadPool(2);
    private final FeedStore store=new FeedStore();
    private final LinkedHashMap<String,Entry> entries=new LinkedHashMap<>(16,.75f,true);
    private DesignFeeds(DesignNet net) {this.net=net;}
    private final class Entry {
        final String url,key;final FeedStore.Feed feed;
        final List<Watch> watchers=new ArrayList<>();
        boolean loading=true,fetching;
        final Runnable tick=()->pump(this);
        Entry(String url,String key) {this.url=url;this.key=key;feed=store.feed(url);}
        long interval() {long n=Long.MAX_VALUE;for(Watch w:watchers)n=Math.min(n,w.interval);return n;}
    }
    private static final class Watch {
        final long interval;final Predicate<String> valid;final Consumer<FeedStore.Snapshot> accept;
        boolean active=true;
        Watch(long interval,Predicate<String> valid,Consumer<FeedStore.Snapshot> accept) {
            this.interval=Math.max(1000,interval);this.valid=valid;this.accept=accept;
        }
    }
    Runnable observe(String url,long interval,String key,Predicate<String> valid,Consumer<FeedStore.Snapshot> accept) {
        if(Looper.myLooper()!=Looper.getMainLooper())throw new IllegalStateException("Subscribe on main");
        Entry entry=entries.get(url);boolean created=entry==null;
        if(created) {entry=new Entry(url,key);entries.put(url,entry);}
        Entry e=entry;Watch w=new Watch(interval,valid,accept);e.watchers.add(w);
        if(created)io.execute(()-> {
            var cached=net.readSnapshot(url,key);
            boolean usable=false;try{usable=cached.body!=null && w.valid.test(cached.body);}catch(RuntimeException ignored){}
            final boolean keep=usable;
            main.post(()-> {if(keep)e.feed.seed(cached.body,cached.checkedAt);e.loading=false;publish(e);pump(e);});
        });
        // A resumed surface receives the other surface's latest successful snapshot immediately.
        if(!e.loading) {w.accept.accept(e.feed.snapshot());pump(e);}
        return ()->{
            w.active=false;e.watchers.remove(w);main.removeCallbacks(e.tick);
            if(!e.watchers.isEmpty())pump(e);
            trimIdle();
        };
    }
    private void publish(Entry e) {
        var snapshot=e.feed.snapshot();
        for(Watch w:new ArrayList<>(e.watchers))if(w.active)w.accept.accept(snapshot);
    }
    private void pump(Entry e) {
        main.removeCallbacks(e.tick);
        if(e.loading || e.watchers.isEmpty())return;
        long interval=e.interval(),now=System.currentTimeMillis();
        if(e.feed.begin(now,interval)) {
            e.fetching=true;publish(e);
            List<Watch> validators=new ArrayList<>(e.watchers);
            io.execute(()-> {
                var answer=net.refreshSnapshot(e.url,e.key,interval,body->{
                    for(Watch w:validators)try{if(w.valid.test(body))return true;}catch(RuntimeException ignored){}
                    return false;
                });
                main.post(()-> {
                    e.fetching=false;
                    e.feed.seed(answer.body,answer.checkedAt);
                    if(answer.error==null)e.feed.success(answer.body,answer.checkedAt);
                    else e.feed.failure(answer.error,answer.attemptedAt);
                    publish(e);pump(e);trimIdle();
                });
            });
        } else {
            main.postDelayed(e.tick,Math.max(1000,e.feed.nextAt(interval)-now));
        }
    }
    private void trimIdle() {
        if(entries.size()<=128)return;
        var iterator=entries.entrySet().iterator();
        while(entries.size()>128 && iterator.hasNext()) {
            var item=iterator.next();Entry e=item.getValue();
            if(e.watchers.isEmpty() && !e.loading && !e.fetching) {main.removeCallbacks(e.tick);store.forget(e.url);iterator.remove();}
        }
    }
}
