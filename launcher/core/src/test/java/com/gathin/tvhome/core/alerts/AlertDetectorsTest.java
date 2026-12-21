package com.gathin.tvhome.core.alerts;

import org.junit.jupiter.api.Test;
import java.time.*;
import java.util.*;
import static org.junit.jupiter.api.Assertions.*;

class AlertDetectorsTest {
    static final long N=AlertEngineTest.NOW;
    static AlertDetectors.AllowanceSample usage(String generation,String window,double pct,long at,boolean fresh) {
        return new AlertDetectors.AllowanceSample("provider","usage-slot",generation,window,N+3600000,pct,at,at+60000,fresh);
    }
    static AlertDetectors.SunsetSample sun(String generation,long clock,long mono,Long sunset,boolean continuous) {
        return new AlertDetectors.SunsetSample("sun-slot",generation,"location",LocalDate.of(2023,11,14),ZoneId.of("UTC"),sunset,clock,mono,continuous);
    }
    static AlertDetectors.GitRecord push(String id,String repo,long at) {
        return new AlertDetectors.GitRecord(id,"PushEvent",repo,at);
    }
    static AlertDetectors.GitSample git(String gen,long at,AlertDetectors.GitRecord... records) {
        return new AlertDetectors.GitSample("feed-slot",gen,at,at+60000,true,true,Set.of("owner/repo"),List.of(records));
    }
    @Test void freshAllowanceCrossing() {
        AlertDetectors d=new AlertDetectors();assertTrue(d.observe(usage("g","window",99,N,true),N).isEmpty());
        var events=d.observe(usage("g","window",100,N+1000,true),N+1000);
        assertEquals(1,events.size());assertEquals(AlertEvent.ALLOWANCE_EXHAUSTED,events.get(0).kind);
        assertEquals(N+3600000,events.get(0).dedupeUntilMs);
        assertTrue(d.observe(usage("g","window",100,N+2000,true),N+2000).isEmpty());
        d.observe(usage("g","window",99,N+3000,true),N+3000);
        assertTrue(d.observe(usage("g","window",100,N+4000,true),N+4000).isEmpty());
    }
    @Test void allowanceInitialStaleResetAndUnknownGenerationSeedSilently() {
        AlertDetectors d=new AlertDetectors();assertTrue(d.observe(usage("g","w",100,N,true),N).isEmpty());
        d=new AlertDetectors();d.observe(usage("g","w",99,N,false),N);assertTrue(d.observe(usage("g","w",100,N+1,true),N+1).isEmpty());
        d=new AlertDetectors();d.observe(usage("g","w",99,N,true),N);assertTrue(d.observe(usage("g","new-window",100,N+1,true),N+1).isEmpty());
        d=new AlertDetectors();d.observe(usage(null,"w",99,N,true),N);assertTrue(d.observe(usage(null,"w",100,N+1,true),N+1).isEmpty());
        d=new AlertDetectors();d.observe(usage("g","w",99,N,true),N);
        assertTrue(d.observe(usage("g","w",100,N+60001,true),N+60001).isEmpty());
        d=new AlertDetectors();d.observe(usage("g","w",99,N,true),N);
        assertTrue(d.observe(new AlertDetectors.AllowanceSample("provider","usage-slot","g","w",N+500,100,N+1000,N+61000,true),N+1000).isEmpty());
    }
    @Test void generationChangeReseeds() {
        AlertDetectors d=new AlertDetectors();d.observe(usage("old","w",99,N,true),N);
        assertTrue(d.observe(usage("new","w",100,N+1,true),N+1).isEmpty());
        d.seed(usage("new","w",99,N+2,true));assertTrue(d.observe(usage("new","w",100,N+3,true),N+3).isEmpty());
    }
    @Test void sunsetOnce() {
        AlertDetectors d=new AlertDetectors();d.seed(sun("g",N,0,N+1000,true));
        assertEquals(1,d.observe(sun("g",N+1000,1000,N+1000,true),N+1000).size());
        assertTrue(d.observe(sun("g",N+2000,2000,N+1000,true),N+2000).isEmpty());
        d.seed(sun("g",N+3000,3000,N+1000,true));assertTrue(d.observe(sun("g",N+4000,4000,N+1000,true),N+4000).isEmpty());
        d=new AlertDetectors();d.seed(sun("g",N,0,null,true));assertTrue(d.observe(sun("g",N+1000,1000,null,true),N+1000).isEmpty());
    }
    @Test void clockJumpDoesNotReplay() {
        AlertDetectors d=new AlertDetectors();d.seed(sun("g",N,0,N+10000,true));
        assertTrue(d.observe(sun("g",N+20000,1000,N+10000,true),N+20000).isEmpty());
        assertTrue(d.observe(sun("g",N+1000,2000,N+10000,true),N+1000).isEmpty());
        assertTrue(d.observe(sun("g",N+10000,11000,N+10000,true),N+10000).isEmpty());
        d=new AlertDetectors();d.seed(sun("g",N,0,N+1000,true));
        assertTrue(d.observe(sun("g",N+1000,1000,N+1000,false),N+1000).isEmpty());
    }
    @Test void gitSelectedFreshPush() {
        AlertDetectors d=new AlertDetectors();d.seed(git("g",N,push("known","owner/repo",N)));
        assertTrue(d.observe(git("g",N+1000,push("known","owner/repo",N)),N+1000).isEmpty());
        assertTrue(d.observe(git("g",N+2000,push("other","other/repo",N+1000)),N+2000).isEmpty());
        assertTrue(d.observe(git("g",N+3000,new AlertDetectors.GitRecord("wrong","ReleaseEvent","owner/repo",N+2000)),N+3000).isEmpty());
        assertEquals(1,d.observe(git("g",N+4000,push("new","owner/repo",N+3000)),N+4000).size());
        assertTrue(d.observe(git("g",N+5000,push("out-of-order","owner/repo",N+1000)),N+5000).isEmpty());
        assertTrue(d.observe(git("g",N+200000,push("late","owner/repo",N+6000)),N+200000).isEmpty());
    }
    @Test void gitDefaultOffAndResumeDoNotCatchUp() {
        AlertDetectors d=new AlertDetectors();
        d.seed(new AlertDetectors.GitSample("feed-slot","g",N,N+60000,true,false,Set.of(),List.of()));
        assertTrue(d.observe(git("g",N+1000,push("new","owner/repo",N+500)),N+1000).isEmpty());
        d.seed(git("g",N+2000,push("missed","owner/repo",N+1500)));
        assertTrue(d.observe(git("g",N+3000,push("missed","owner/repo",N+1500)),N+3000).isEmpty());
        assertTrue(d.observe(git("changed",N+4000,push("initial","owner/repo",N+3500)),N+4000).isEmpty());
    }
    @Test void githubWatermarkSurvivesRestartAndBatchOrder() {
        AlertLedger ledger=AlertEngineTest.ready();AlertDetectors d=new AlertDetectors(ledger);
        d.seed(git("g",N,push("known","owner/repo",N)));
        var events=d.observe(git("g",N+3000,push("second","owner/repo",N+2000),push("first","owner/repo",N+1000)),N+3000);
        assertEquals(2,events.size());assertEquals(N+2000,ledger.watermark("github","g",N+3000));
        AlertLedger restored=AlertLedger.decode(ledger.encode(N+3000),N+4000);d=new AlertDetectors(restored);
        d.seed(git("g",N+4000));
        assertTrue(d.observe(git("g",N+5000,push("evicted","owner/repo",N+1000)),N+5000).isEmpty());
    }
    @Test void allowanceResetBoundaryIsPartOfTransitionIdentity() {
        AlertDetectors d=new AlertDetectors();d.seed(usage("g","same-pool",99,N,true));
        AlertEvent first=d.observe(usage("g","same-pool",100,N+1,true),N+1).get(0);
        long next=N+3600001;
        d.observe(new AlertDetectors.AllowanceSample("provider","usage-slot","g","same-pool",next+3600000,99,next,next+60000,true),next);
        var events=d.observe(new AlertDetectors.AllowanceSample("provider","usage-slot","g","same-pool",next+3600000,100,next+1,next+60001,true),next+1);
        assertEquals(1,events.size());assertNotEquals(first.key,events.get(0).key);
    }
    @Test void gitActivationCutoffRejectsDelayedPreResumeEvents() {
        for(int mode=0;mode<4;mode++) {
            AlertLedger ledger=AlertEngineTest.ready();
            if(mode==3) {
                ledger.advanceWatermark("github","g",N-10000,N);
                ledger=AlertLedger.decode(ledger.encode(N),N);
            }
            AlertDetectors d=new AlertDetectors(ledger);
            if(mode==1)d.seed(git("g",N-20000,push("before-pause","owner/repo",N-30000)));
            if(mode==2) {
                d.seed(git("old-binding",N-20000));
                assertTrue(d.observe(git("g",N,push("known","owner/repo",N-10000)),N).isEmpty());
            } else d.seed(git("g",N,push("known","owner/repo",N-10000)));
            var events=d.observe(git("g",N+10000,
                    push("late-before-resume","owner/repo",N-5000),
                    push("at-resume","owner/repo",N),
                    push("after-resume","owner/repo",N+5000)),N+10000);
            assertEquals(List.of("after-resume"),events.stream().map(e->e.key).toList(),"seed mode "+mode);
            assertTrue(d.observe(git("g",N+11000,push("after-resume","owner/repo",N+5000)),N+11000).isEmpty());
        }
    }
}
