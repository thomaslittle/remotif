package com.gathin.tvhome.core.alerts;

import org.junit.jupiter.api.Test;
import static org.junit.jupiter.api.Assertions.*;

class AlertEngineTest {
    static final long NOW = 1_700_000_000_000L;
    static AlertPreferences enabled() { return AlertPreferences.parse("{\"enabled\":true}"); }
    static AlertLedger ready() { AlertLedger l = new AlertLedger(); l.markSeeded(); return l; }
    static AlertEngine engine() { AlertEngine e = new AlertEngine(enabled(), ready()); e.setVisible(true, 1); return e; }
    static AlertEvent event(String key, long at) { return event("b" + key, key, at, 1); }
    static AlertEvent event(String binding, String key, long at, int priority) {
        return new AlertEvent("test", binding, AlertEvent.SUNSET, key, at, at, at + 120000, priority, "Title", "Body", null);
    }
    @Test void hiddenNeverDelivers() {
        AlertEngine e = new AlertEngine(enabled(), ready()); e.setVisible(false, 1);
        assertEquals(AlertEngine.OfferResult.HIDDEN, e.offer(event("x", NOW), NOW, 0, 1));
        assertTrue(e.poll(NOW, 0, 1).isEmpty());
        e.setVisible(true, 2); assertTrue(e.poll(NOW, 1, 2).isEmpty());
        assertEquals(AlertEngine.OfferResult.STALE_EPOCH, e.offer(event("y", NOW), NOW, 1, 1));
    }
    @Test void boundedQueueExpires() {
        AlertEngine e=engine();
        for(int i=0;i<10;i++) e.offer(event("x"+i,NOW), NOW, 0, 1);
        assertEquals(3,e.waitingCount());
        assertTrue(e.poll(NOW+120001,120001,1).isEmpty()); assertEquals(0,e.waitingCount());
    }
    @Test void noiseBudget() {
        AlertEngine e=engine();
        for(int i=0;i<3;i++) {
            long m=i*10000L; e.offer(event("x"+i,NOW+m),NOW+m,m,1);
            assertTrue(e.poll(NOW+m,m,1).isPresent());e.finished(m+6000);
            e.offer(event("early"+i,NOW+m+1),NOW+m+1,m+1,1);
            assertTrue(e.poll(NOW+m+9999,m+9999,1).isEmpty());
        }
        assertEquals(AlertEngine.OfferResult.RATE_LIMITED,e.offer(event("four",NOW+30000),NOW+30000,30000,1));
        assertTrue(e.poll(NOW+30000,30000,1).isEmpty());
        e.offer(event("later",NOW+300000),NOW+300000,300000,1);
        assertTrue(e.poll(NOW+300000,300000,1).isPresent());
    }
    @Test void perSourceCooldown() {
        AlertEngine e=engine(); e.offer(event("same","1",NOW,1),NOW,0,1); assertTrue(e.poll(NOW,0,1).isPresent());e.finished(6000);
        assertEquals(AlertEngine.OfferResult.RATE_LIMITED,e.offer(event("same","2",NOW+10000,1),NOW+10000,10000,1));
        assertEquals(AlertEngine.OfferResult.ACCEPTED,e.offer(event("same","3",NOW+60000,1),NOW+60000,60000,1));
    }
    @Test void dedupeSurvivesRestart() {
        AlertLedger l=ready(); AlertEngine e=new AlertEngine(enabled(),l);e.setVisible(true,1);
        AlertEvent a=event("same",NOW);e.offer(a,NOW,0,1);assertTrue(e.poll(NOW,0,1).isPresent());
        AlertLedger restored=AlertLedger.decode(l.encode(NOW),NOW+1000);restored.markSeeded();
        AlertEngine next=new AlertEngine(enabled(),restored);next.setVisible(true,2);
        assertEquals(AlertEngine.OfferResult.DUPLICATE,next.offer(a,NOW+1000,0,2));
    }
    @Test void disableClearsCurrent() {
        AlertEngine e=engine();e.offer(event("x",NOW),NOW,0,1);assertTrue(e.poll(NOW,0,1).isPresent());
        e.offer(event("y",NOW),NOW,0,1);e.updatePreferences(AlertPreferences.parse("{}"));
        assertFalse(e.hasCurrent());assertEquals(0,e.waitingCount());assertTrue(e.poll(NOW,1,1).isEmpty());
    }
    @Test void visibilityLossClearsAndOldEpochCannotRegainLease() {
        AlertEngine e=engine();e.offer(event("x",NOW),NOW,0,1);e.poll(NOW,0,1);
        e.setVisible(false,2);e.setVisible(true,1);assertFalse(e.hasCurrent());
        assertEquals(AlertEngine.OfferResult.STALE_EPOCH,e.offer(event("old",NOW),NOW,1,1));
    }
    @Test void priorityAndCoalescing() {
        AlertEngine e=engine();
        e.offer(event("low",NOW),NOW,0,1);e.offer(event("high","h",NOW,3),NOW,0,1);
        assertEquals("h",e.poll(NOW,0,1).orElseThrow().key);
        AlertEngine c=engine();
        for(int i=0;i<2;i++)c.offer(new AlertEvent("test","b",AlertEvent.SUNSET,"c"+i,NOW,NOW,NOW+120000,1,"T","B","repo"),NOW,0,1);
        assertEquals(1,c.waitingCount()); assertEquals("c1",c.poll(NOW,0,1).orElseThrow().key);
    }
    @Test void wallClockRollbackDoesNotBypassCooldown() {
        AlertEngine e=engine();e.offer(event("1",NOW),NOW,100000,1);e.poll(NOW,100000,1);e.finished(106000);
        e.offer(event("2",NOW-1000),NOW-1000,106001,1);
        assertTrue(e.poll(NOW-1000,109999,1).isEmpty());
        assertTrue(e.poll(NOW-1000,110000,1).isPresent());
    }
    @Test void quietHoursEnteringCancelsCurrentAndQueue() {
        AlertPreferences p=AlertPreferences.parse("{\"enabled\":true,\"quietHours\":{\"enabled\":true,\"start\":\"22:00\",\"end\":\"07:00\",\"zone\":\"UTC\"}}");
        AlertEngine e=new AlertEngine(p,ready());e.setVisible(true,1);
        long t=java.time.Instant.parse("2026-10-29T21:59:59Z").toEpochMilli();
        e.offer(event("1",t),t,0,1);e.poll(t,0,1);e.offer(event("2",t),t,0,1);
        assertTrue(e.poll(t+1000,1000,1).isEmpty());assertFalse(e.hasCurrent());assertEquals(0,e.waitingCount());
    }
    @Test void suppressedEventsAreConsumedInsteadOfReplayed() {
        AlertLedger ledger=ready();AlertEngine e=new AlertEngine(enabled(),ledger);e.setVisible(false,1);
        AlertEvent a=event("hidden",NOW);assertEquals(AlertEngine.OfferResult.HIDDEN,e.offer(a,NOW,0,1));
        e.setVisible(true,2);assertEquals(AlertEngine.OfferResult.DUPLICATE,e.offer(a,NOW+1,1,2));
        e.updatePreferences(AlertPreferences.parse("{}"));AlertEvent b=event("disabled",NOW+2);
        assertEquals(AlertEngine.OfferResult.DISABLED,e.offer(b,NOW+2,2,2));e.updatePreferences(enabled());
        assertEquals(AlertEngine.OfferResult.DUPLICATE,e.offer(b,NOW+3,3,2));
    }
}
