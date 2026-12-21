package com.gathin.tvhome.core.alerts;
import org.junit.jupiter.api.Test;
import static org.junit.jupiter.api.Assertions.*;
class AlertLedgerTest {
    @Test void corruptLedgerSeedsSilently() {
        for(String s:new String[]{null,"broken","{}","{\"schemaVersion\":99}","{\"schemaVersion\":1,\"records\":[{}],\"watermarks\":[]}"}) {
            AlertLedger l=AlertLedger.decode(s,AlertEngineTest.NOW);assertTrue(l.needsReseed());assertEquals(0,l.size());
            AlertEngine e=new AlertEngine(AlertEngineTest.enabled(),l);e.setVisible(true,1);
            assertEquals(AlertEngine.OfferResult.RESEED_REQUIRED,e.offer(AlertEngineTest.event("x",AlertEngineTest.NOW),AlertEngineTest.NOW,0,1));
        }
    }
    @Test void boundedHashedPayloadFreePersistence() {
        AlertLedger l=AlertEngineTest.ready();long n=AlertEngineTest.NOW;
        for(int i=0;i<600;i++)l.record(AlertEngineTest.event("secret"+i,n),n);
        assertEquals(512,l.size());String json=l.encode(n);assertFalse(json.contains("secret"));assertFalse(json.contains("Title"));
        AlertLedger r=AlertLedger.decode(json,n);assertEquals(512,r.size());assertTrue(r.needsReseed());
        assertEquals(0,AlertLedger.decode(json,n+48*3600000L).size());
    }
    @Test void watermarkSurvivesEventEviction() {
        AlertLedger l=AlertEngineTest.ready();long n=AlertEngineTest.NOW;
        l.advanceWatermark("github","binding",n,n);
        for(int i=0;i<600;i++)l.record(AlertEngineTest.event("x"+i,n),n);
        AlertLedger r=AlertLedger.decode(l.encode(n),n);
        assertEquals(n,r.watermark("github","binding",n));
        assertTrue(r.size()<=512);
    }
    @Test void retentionCapsAllowanceAt35Days() {
        long n=AlertEngineTest.NOW;AlertLedger l=AlertEngineTest.ready();
        AlertEvent a=new AlertEvent("p","b",AlertEvent.ALLOWANCE_EXHAUSTED,"w",n,n,n+120000,3,"T","B",null);
        l.record(a,n,n+90L*86400000);
        assertTrue(l.contains(a,n+34L*86400000));assertFalse(l.contains(a,n+35L*86400000));
    }
}
