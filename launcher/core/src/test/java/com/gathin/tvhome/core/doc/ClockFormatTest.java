package com.gathin.tvhome.core.doc;
import static org.junit.jupiter.api.Assertions.assertEquals;
import org.junit.jupiter.api.Test;
class ClockFormatTest {
    private ThemeDocument doc(String home,String saver) {
        return DocumentLoader.load("{\"schemaVersion\":1,\"surfaces\":{\"home\":{\"widgets\":[{\"id\":\"clock\",\"type\":\"clock\",\"props\":{\"format\":\""+home+"\"}}]},\"screensaver\":{\"widgets\":[{\"id\":\"time\",\"type\":\"clock\",\"props\":{\"format\":\""+saver+"\"}}]}}}");
    }
    @Test void existingTvOptionOverridesTheAuthoredClock() {
        assertEquals("12h",ClockFormat.resolve(doc("24h","24h"),"screensaver","12h"));
        assertEquals("24h",ClockFormat.resolve(doc("12h","12h"),"screensaver","24h"));
    }
    @Test void designEditsOnEachSurfaceAreTheFallbackWhenThereIsNoTvOverride() {
        assertEquals("12h",ClockFormat.resolve(doc("24h","12h"),"screensaver","design"));
        assertEquals("24h",ClockFormat.resolve(doc("24h","12h"),"home","design"));
        assertEquals("24h",ClockFormat.resolve(doc("12h","24h"),"screensaver","design"));
    }
    @Test void aSurfaceWithoutAClockFollowsHomeAndAbsentDesignDefaultsLikeTheClockWidget() {
        ThemeDocument d=DocumentLoader.load("{\"schemaVersion\":1,\"surfaces\":{\"home\":{\"widgets\":[{\"id\":\"c\",\"type\":\"clock\",\"props\":{\"format\":\"12h\"}}]},\"screensaver\":{\"widgets\":[]}}}");
        assertEquals("12h",ClockFormat.resolve(d,"screensaver","design"));
        assertEquals("24h",ClockFormat.resolve(null,"screensaver","design"));
    }
}
