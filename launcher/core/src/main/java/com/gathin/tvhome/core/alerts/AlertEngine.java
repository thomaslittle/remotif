package com.gathin.tvhome.core.alerts;

import java.util.*;

/** Pure queue/rate policy; caller owns one serialized runtime and clears pixels on cancellation. */
public final class AlertEngine {
    public enum OfferResult { ACCEPTED, COALESCED, HIDDEN, STALE_EPOCH, DISABLED, QUIET_HOURS,
        EXPIRED, DUPLICATE, RATE_LIMITED, RESEED_REQUIRED, SOURCE_NOT_SELECTED, STALE_TIME, OVERFLOW }
    private AlertPreferences prefs;
    private final AlertLedger ledger;
    private boolean visible;
    private long epoch=Long.MIN_VALUE, lastMono=Long.MIN_VALUE;
    private Long lastStart;
    private AlertEvent current;
    private final List<AlertEvent> waiting=new ArrayList<>(3);
    private final ArrayDeque<Long> starts=new ArrayDeque<>(3);
    private final LinkedHashMap<String,Long> sourceStarts=new LinkedHashMap<>();

    public AlertEngine(AlertPreferences prefs,AlertLedger ledger) {this.prefs=Objects.requireNonNull(prefs);this.ledger=Objects.requireNonNull(ledger);}
    public synchronized void setVisible(boolean visible,long epoch) {
        if(epoch<this.epoch)return;
        if(epoch!=this.epoch||!visible)clear();
        this.epoch=epoch;this.visible=visible;
    }
    public synchronized void updatePreferences(AlertPreferences prefs) {this.prefs=Objects.requireNonNull(prefs);clear();}
    public synchronized int waitingCount() {return waiting.size();}
    public synchronized boolean hasCurrent() {return current!=null;}

    public synchronized OfferResult offer(AlertEvent event,long wallMs,long monoMs,long epoch) {
        Objects.requireNonNull(event);
        if(epoch!=this.epoch)return OfferResult.STALE_EPOCH;
        if(!time(monoMs))return OfferResult.STALE_TIME;
        if(!visible){clear();consumeSuppressed(event,wallMs);return OfferResult.HIDDEN;}
        if(!prefs.enabled){clear();consumeSuppressed(event,wallMs);return OfferResult.DISABLED;}
        if(prefs.isQuiet(wallMs)){clear();consumeSuppressed(event,wallMs);return OfferResult.QUIET_HOURS;}
        if(!prefs.enabledKinds.contains(event.kind)){consumeSuppressed(event,wallMs);return OfferResult.DISABLED;}
        if(AlertEvent.GITHUB_PUSH.equals(event.kind)&&!selected(event)){consumeSuppressed(event,wallMs);return OfferResult.SOURCE_NOT_SELECTED;}
        if(!event.fresh(wallMs))return OfferResult.EXPIRED;
        if(ledger.needsReseed())return OfferResult.RESEED_REQUIRED;
        if(ledger.contains(event,wallMs))return OfferResult.DUPLICATE;
        // Mark consumed before suppression: a dropped transition is never queued for replay.
        ledger.record(event,wallMs);expire(wallMs);
        if(limited(event,monoMs))return OfferResult.RATE_LIMITED;
        if(event.coalesceKey!=null)for(int i=0;i<waiting.size();i++) {
            AlertEvent old=waiting.get(i);
            if(old.provider.equals(event.provider)&&old.bindingGeneration.equals(event.bindingGeneration)
                    &&old.kind.equals(event.kind)&&event.coalesceKey.equals(old.coalesceKey)) {
                if(event.occurredAtMs>=old.occurredAtMs)waiting.set(i,event);return OfferResult.COALESCED;
            }
        }
        if(waiting.size()==3) {
            int lowest=0;for(int i=1;i<waiting.size();i++)if(waiting.get(i).priority<waiting.get(lowest).priority)lowest=i;
            if(event.priority<waiting.get(lowest).priority)return OfferResult.OVERFLOW;
            waiting.remove(lowest);
        }
        waiting.add(event);return OfferResult.ACCEPTED;
    }

    public synchronized Optional<AlertEvent> poll(long wallMs,long monoMs,long epoch) {
        if(epoch!=this.epoch)return Optional.empty();
        if(!time(monoMs))return Optional.empty();
        if(!visible||!prefs.enabled||prefs.isQuiet(wallMs)){clear();return Optional.empty();}
        expire(wallMs);
        if(current!=null||ledger.needsReseed()||lastStart!=null&&monoMs-lastStart<10000)return Optional.empty();
        while(!waiting.isEmpty()) {
            int highest=0;for(int i=1;i<waiting.size();i++)if(waiting.get(i).priority>waiting.get(highest).priority)highest=i;
            AlertEvent e=waiting.remove(highest);
            if(limited(e,monoMs))continue;
            current=e;lastStart=monoMs;starts.addLast(monoMs);sourceStarts.put(source(e),monoMs);
            while(sourceStarts.size()>512)sourceStarts.remove(sourceStarts.keySet().iterator().next());
            return Optional.of(e);
        }
        return Optional.empty();
    }
    /** Runtime must fence animation callbacks by its epoch before calling this. */
    public synchronized void finished(long monoMs) {if(time(monoMs))current=null;}
    private boolean selected(AlertEvent event) {
        AlertPreferences.SourceBinding binding=prefs.sourceBindings.get(event.bindingGeneration);
        return binding!=null&&binding.provider.equals(event.provider)
                &&(binding.repositories.isEmpty()||binding.repositories.contains(event.coalesceKey));
    }
    private void consumeSuppressed(AlertEvent event,long wall) {
        if(!ledger.needsReseed()&&event.fresh(wall))ledger.record(event,wall);
    }
    private boolean time(long mono) {if(mono<lastMono)return false;lastMono=mono;return true;}
    private void clear() {waiting.clear();current=null;}
    private void expire(long wall) {waiting.removeIf(e->!e.fresh(wall));if(current!=null&&!current.fresh(wall))current=null;}
    private boolean limited(AlertEvent e,long mono) {
        while(!starts.isEmpty()&&mono-starts.peekFirst()>=300000)starts.removeFirst();
        sourceStarts.values().removeIf(t->mono-t>=60000);
        Long previous=sourceStarts.get(source(e));return starts.size()>=3||previous!=null&&mono-previous<60000;
    }
    private static String source(AlertEvent e) {return AlertLedger.hash(e.provider,e.bindingGeneration,e.kind);}
}
