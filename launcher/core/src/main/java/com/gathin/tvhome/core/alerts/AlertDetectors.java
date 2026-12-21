package com.gathin.tvhome.core.alerts;

import java.time.*;
import java.util.*;

/** Pure transitions over existing adapters' snapshots: no fetches, timers, accounts or Android APIs. */
public final class AlertDetectors {
    private final AlertLedger ledger;
    private final LinkedHashMap<String,SourceSample> baselines=new LinkedHashMap<>();
    private final LinkedHashMap<String,GitState> gitStates=new LinkedHashMap<>();
    private final LinkedHashSet<String> consumed=new LinkedHashSet<>();

    public AlertDetectors() {this(new AlertLedger());}
    public AlertDetectors(AlertLedger ledger) {this.ledger=Objects.requireNonNull(ledger);}

    /** Activation/resume/reconnect must call this with the latest snapshot, even if exhausted/past sunset. */
    public synchronized void seed(SourceSample sample) {
        Objects.requireNonNull(sample);
        seedAt(sample,sample.observedAtMs);
    }

    public synchronized List<AlertEvent> observe(SourceSample sample,long nowMs) {
        Objects.requireNonNull(sample);
        String slot=sample.slot();SourceSample previous=baselines.get(slot);
        if(!valid(sample,nowMs)) {baselines.remove(slot);gitStates.remove(slot);return List.of();}
        if(previous==null||!Objects.equals(previous.bindingGeneration,sample.bindingGeneration)) {
            seedAt(sample,nowMs);return List.of();
        }
        // Late snapshots must not roll baselines/watermarks backwards or invent a crossing.
        if(sample.observedAtMs<=previous.observedAtMs)return List.of();
        if(!valid(previous,nowMs)) {seedAt(sample,nowMs);return List.of();}
        List<AlertEvent> out;
        if(sample instanceof AllowanceSample)out=allowance((AllowanceSample)previous,(AllowanceSample)sample,nowMs);
        else if(sample instanceof SunsetSample)out=sunset((SunsetSample)previous,(SunsetSample)sample,nowMs);
        else out=github((GitSample)previous,(GitSample)sample,nowMs);
        baselines.put(slot,sample);
        return out;
    }

    private void seedAt(SourceSample sample,long now) {
        String slot=sample.slot();
        if(!valid(sample,now)){baselines.remove(slot);gitStates.remove(slot);return;}
        baselines.put(slot,sample);
        if(sample instanceof AllowanceSample) {
            AllowanceSample a=(AllowanceSample)sample;
            if(a.usedPercent>=100)consume(allowanceKey(a));
        } else if(sample instanceof SunsetSample) {
            SunsetSample s=(SunsetSample)sample;
            if(s.sunsetAtMs!=null&&s.clockAtMs>=s.sunsetAtMs)consume(sunsetKey(s));
        } else {
            GitSample g=(GitSample)sample;
            GitState state=new GitState(now);state.watermark=ledger.watermark(g.provider,g.bindingGeneration,now);
            for(GitRecord record:g.records) {
                state.known.add(record.id);
                if(record.occurredAtMs<=now)state.watermark=Math.max(state.watermark,record.occurredAtMs);
            }
            gitStates.put(slot,state);
            if(state.watermark>=0)ledger.advanceWatermark(g.provider,g.bindingGeneration,state.watermark,now);
        }
        while(baselines.size()>128) {
            String first=baselines.keySet().iterator().next();baselines.remove(first);gitStates.remove(first);
        }
    }

    private List<AlertEvent> allowance(AllowanceSample before,AllowanceSample after,long now) {
        if(!before.windowKey.equals(after.windowKey)||before.windowEndsAtMs!=after.windowEndsAtMs) {
            seedAt(after,now);return List.of();
        }
        String key=allowanceKey(after);
        if(after.usedPercent<100)return List.of();
        boolean already=consumed.contains(key);consume(key);
        if(before.usedPercent>=100||already)return List.of();
        AlertEvent event=new AlertEvent(after.provider,after.bindingGeneration,AlertEvent.ALLOWANCE_EXHAUSTED,
                AlertLedger.hash(after.windowKey,Long.toString(after.windowEndsAtMs)),after.observedAtMs,now,AlertEvent.add(after.observedAtMs,AlertEvent.FRESHNESS_MS),
                3,"Allowance exhausted","The current allowance window has reached its limit.",null)
                .withDedupeUntilMs(after.windowEndsAtMs);
        return List.of(event);
    }

    private List<AlertEvent> sunset(SunsetSample before,SunsetSample after,long now) {
        String key=sunsetKey(after);
        if(!before.locationKey.equals(after.locationKey)||!before.date.equals(after.date)
                ||!before.zone.equals(after.zone)||!Objects.equals(before.sunsetAtMs,after.sunsetAtMs)) {
            seedAt(after,now);return List.of();
        }
        long wallDelta=after.clockAtMs-before.clockAtMs,monoDelta=after.monoMs-before.monoMs;
        if(!before.continuous||!after.continuous||monoDelta<0||wallDelta<0
                ||monoDelta>AlertEvent.FRESHNESS_MS||Math.abs(wallDelta-monoDelta)>2000) {
            if(after.sunsetAtMs!=null&&after.clockAtMs>=after.sunsetAtMs)consume(key);
            return List.of();
        }
        if(after.sunsetAtMs==null||before.clockAtMs>=after.sunsetAtMs||after.clockAtMs<after.sunsetAtMs)return List.of();
        if(!consume(key))return List.of();
        AlertEvent event=new AlertEvent("sun",after.bindingGeneration,AlertEvent.SUNSET,
                key,after.sunsetAtMs,now,AlertEvent.add(after.sunsetAtMs,AlertEvent.FRESHNESS_MS),
                2,"Sunset","The sun is setting at your selected location.",null);
        return event.fresh(now)?List.of(event):List.of();
    }

    private List<AlertEvent> github(GitSample before,GitSample after,long now) {
        if(before.selected!=after.selected||!before.selectedRepositories.equals(after.selectedRepositories)) {
            seedAt(after,now);return List.of();
        }
        GitState state=gitStates.get(after.slot());
        if(state==null){seedAt(after,now);return List.of();}
        long floor=state.watermark;
        List<GitRecord> ordered=new ArrayList<>(after.records);
        ordered.sort(Comparator.comparingLong((GitRecord r)->r.occurredAtMs).thenComparing(r->r.id));
        List<AlertEvent> out=new ArrayList<>();
        for(GitRecord record:ordered) {
            if(record.occurredAtMs>now)continue;
            boolean known=!state.known.add(record.id);
            state.watermark=Math.max(state.watermark,record.occurredAtMs);
            if(!after.selected||known||record.occurredAtMs<=state.activationCutoffAtMs
                    ||record.occurredAtMs<=floor||!record.type.equals("PushEvent")
                    ||!after.selectedRepositories.isEmpty()&&!after.selectedRepositories.contains(record.repository)
                    ||now-record.occurredAtMs>=AlertEvent.FRESHNESS_MS)continue;
            AlertEvent e=new AlertEvent("github",after.bindingGeneration,AlertEvent.GITHUB_PUSH,
                    record.id,record.occurredAtMs,now,AlertEvent.add(record.occurredAtMs,AlertEvent.FRESHNESS_MS),
                    1,"New GitHub push",record.repository,record.repository);
            out.add(e);
        }
        while(state.known.size()>512)state.known.remove(state.known.iterator().next());
        if(state.watermark>=0)ledger.advanceWatermark(after.provider,after.bindingGeneration,state.watermark,now);
        return List.copyOf(out);
    }

    private static boolean valid(SourceSample sample,long now) {
        if(sample.bindingGeneration==null||!sample.fresh||sample.observedAtMs<0
                ||sample.observedAtMs>now||sample.validUntilMs<=now)return false;
        if(sample instanceof AllowanceSample) {
            AllowanceSample a=(AllowanceSample)sample;
            return Double.isFinite(a.usedPercent)&&a.usedPercent>=0&&a.windowEndsAtMs>now;
        }
        return true;
    }
    private boolean consume(String key) {
        boolean added=consumed.add(key);while(consumed.size()>512)consumed.remove(consumed.iterator().next());return added;
    }
    private static String allowanceKey(AllowanceSample a) {return AlertLedger.hash(a.provider,a.bindingGeneration,AlertEvent.ALLOWANCE_EXHAUSTED,a.windowKey,Long.toString(a.windowEndsAtMs));}
    private static String sunsetKey(SunsetSample s) {return AlertLedger.hash("sun",s.bindingGeneration,s.locationKey,s.date.toString(),s.zone.getId());}
    private static final class GitState {
        // The last known event may predate activation; its watermark cannot stand in for this cutoff.
        final long activationCutoffAtMs;
        long watermark=-1;
        final LinkedHashSet<String> known=new LinkedHashSet<>();
        GitState(long activationCutoffAtMs) {this.activationCutoffAtMs=activationCutoffAtMs;}
    }

    /** sourceId identifies the adapter slot; bindingGeneration changes for account/pool/feed/location changes. */
    public abstract static class SourceSample {
        public final String provider, sourceId, bindingGeneration;
        public final long observedAtMs, validUntilMs;
        public final boolean fresh;
        private SourceSample(String provider,String sourceId,String bindingGeneration,long observedAtMs,long validUntilMs,boolean fresh) {
            this.provider=AlertEvent.identity(provider);this.sourceId=AlertEvent.identity(sourceId);
            this.bindingGeneration=bindingGeneration==null?null:AlertEvent.identity(bindingGeneration);
            this.observedAtMs=observedAtMs;this.validUntilMs=validUntilMs;this.fresh=fresh;
        }
        final String slot() {return AlertLedger.hash(getClass().getSimpleName(),provider,sourceId);}
    }
    public static final class AllowanceSample extends SourceSample {
        public final String windowKey;
        public final long windowEndsAtMs;
        public final double usedPercent;
        public AllowanceSample(String provider,String sourceId,String bindingGeneration,String windowKey,
                               long windowEndsAtMs,double usedPercent,long observedAtMs,long validUntilMs,boolean fresh) {
            super(provider,sourceId,bindingGeneration,observedAtMs,validUntilMs,fresh);
            this.windowKey=AlertEvent.identity(windowKey);this.windowEndsAtMs=windowEndsAtMs;this.usedPercent=usedPercent;
        }
    }
    public static final class SunsetSample extends SourceSample {
        public final String locationKey;
        public final LocalDate date;
        public final ZoneId zone;
        public final Long sunsetAtMs;
        public final long clockAtMs,monoMs;
        public final boolean continuous;
        /** continuous=false after a paused clock, disconnect, resume or any unproven interval. */
        public SunsetSample(String sourceId,String bindingGeneration,String locationKey,LocalDate date,ZoneId zone,
                            Long sunsetAtMs,long clockAtMs,long monoMs,boolean continuous) {
            super("sun",sourceId,bindingGeneration,clockAtMs,AlertEvent.add(clockAtMs,AlertEvent.FRESHNESS_MS),true);
            this.locationKey=AlertEvent.identity(locationKey);this.date=Objects.requireNonNull(date);this.zone=Objects.requireNonNull(zone);
            this.sunsetAtMs=sunsetAtMs;this.clockAtMs=clockAtMs;this.monoMs=monoMs;this.continuous=continuous;
            if(sunsetAtMs!=null&&sunsetAtMs<0)throw new IllegalArgumentException("Invalid sunset");
        }
    }
    public static final class GitRecord {
        public final String id,type,repository;
        public final long occurredAtMs;
        public GitRecord(String id,String type,String repository,long occurredAtMs) {
            this.id=AlertEvent.identity(id);this.type=AlertEvent.identity(type);this.repository=AlertEvent.identity(repository);
            this.occurredAtMs=occurredAtMs;
            if(occurredAtMs<0)throw new IllegalArgumentException("Invalid occurrence");
        }
    }
    public static final class GitSample extends SourceSample {
        public final boolean selected;
        public final Set<String> selectedRepositories;
        public final List<GitRecord> records;
        /** Empty repositories means all repositories in an explicitly selected public feed. */
        public GitSample(String sourceId,String bindingGeneration,long observedAtMs,long validUntilMs,boolean fresh,
                         boolean selected,Set<String> selectedRepositories,List<GitRecord> records) {
            super("github",sourceId,bindingGeneration,observedAtMs,validUntilMs,fresh);
            if(selectedRepositories.size()>128||records.size()>100)throw new IllegalArgumentException("Oversized Git sample");
            selectedRepositories.forEach(AlertEvent::identity);
            this.selected=selected;this.selectedRepositories=Set.copyOf(selectedRepositories);this.records=List.copyOf(records);
        }
    }
}
