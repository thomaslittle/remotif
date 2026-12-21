package com.gathin.tvhome.core.alerts;
import org.junit.jupiter.api.Test;
import static org.junit.jupiter.api.Assertions.*;
class AlertPreferencesTest {
    @Test void defaultsAndCanonicalRoundTrip() {
        AlertPreferences p=AlertPreferences.parse("{}");assertFalse(p.enabled);assertFalse(p.soundEnabled);
        assertEquals(6,p.durationSeconds);assertEquals("top_right",p.position);
        assertTrue(p.enabledKinds.contains(AlertEvent.SUNSET));assertTrue(p.enabledKinds.contains(AlertEvent.ALLOWANCE_EXHAUSTED));
        assertFalse(p.enabledKinds.contains(AlertEvent.GITHUB_PUSH));assertEquals(p.toJson(),AlertPreferences.parse(p.toJson()).toJson());
        assertThrows(UnsupportedOperationException.class,()->p.enabledKinds.add("x"));
    }
    @Test void rejectInvalidPreferences() {
        for(String s:new String[]{"null","[]","{\"schemaVersion\":2}","{\"enabled\":\"true\"}","{\"unknown\":1}","{\"durationSeconds\":5}","{\"durationSeconds\":6.1}","{\"position\":\"middle\"}","{\"enabledKinds\":[\"ci_failure\"]}","{\"quietHours\":{\"enabled\":true,\"start\":\"22:00\",\"end\":\"07:00\",\"zone\":\"No/SuchZone\"}}","{\"quietHours\":{\"enabled\":true}}"})assertThrows(IllegalArgumentException.class,()->AlertPreferences.parse(s),s);
    }
    @Test void quietHoursOvernight() {
        AlertPreferences p=AlertPreferences.parse("{\"quietHours\":{\"enabled\":true,\"start\":\"22:00\",\"end\":\"07:00\",\"zone\":\"America/New_York\"}}");
        assertTrue(p.isQuiet(java.time.Instant.parse("2026-10-30T02:00:00Z").toEpochMilli()));
        assertTrue(p.isQuiet(java.time.Instant.parse("2026-10-30T10:59:59Z").toEpochMilli()));
        assertFalse(p.isQuiet(java.time.Instant.parse("2026-10-30T11:00:00Z").toEpochMilli()));
    }
    @Test void untrustedTextIsBounded() {
        long n=AlertEngineTest.NOW;AlertEvent a=new AlertEvent("p","b",AlertEvent.SUNSET,"k",n,n,n+120000,1,"😀".repeat(200)+"\u0000","a\n\t\u001b".repeat(400),null);
        assertEquals(120,a.title.codePointCount(0,a.title.length()));assertTrue(a.body.codePointCount(0,a.body.length())<=300);
        assertFalse(a.body.codePoints().anyMatch(Character::isISOControl));
        assertThrows(IllegalArgumentException.class,()->new AlertEvent("p","b",AlertEvent.SUNSET,"x".repeat(257),n,n,n+1,1,"t","b",null));
    }
    @Test void selectedFeedAndRepositoryFiltersShareCanonicalPreferences() {
        AlertPreferences p=AlertPreferences.parse("{\"enabled\":true,\"enabledKinds\":[\"github_push\"],\"sourceBindings\":[{\"provider\":\"github\",\"bindingGeneration\":\"opaque-feed\",\"repositories\":[\"owner/repo\"]}]}");
        assertEquals(p.toJson(),AlertPreferences.parse(p.toJson()).toJson());
        AlertEngine e=new AlertEngine(p,AlertEngineTest.ready());e.setVisible(true,1);long n=AlertEngineTest.NOW;
        AlertEvent selected=new AlertEvent("github","opaque-feed",AlertEvent.GITHUB_PUSH,"1",n,n,n+120000,1,"Push","owner/repo","owner/repo");
        assertEquals(AlertEngine.OfferResult.ACCEPTED,e.offer(selected,n,0,1));
        AlertEvent other=new AlertEvent("github","other-feed",AlertEvent.GITHUB_PUSH,"2",n,n,n+120000,1,"Push","other/repo","other/repo");
        assertEquals(AlertEngine.OfferResult.SOURCE_NOT_SELECTED,e.offer(other,n,0,1));
    }
}
