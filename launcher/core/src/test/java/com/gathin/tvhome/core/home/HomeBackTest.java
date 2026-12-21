package com.gathin.tvhome.core.home;
import static org.junit.jupiter.api.Assertions.*;
import org.junit.jupiter.api.Test;
class HomeBackTest {
    @Test void onlyTheVisibleHomeRootCanRequestTheScreensaver() {
        HomeBack back=new HomeBack();back.resumed(1000);
        assertFalse(back.request(1600,false),"nested content owns Back");
        assertTrue(back.request(1600,true));
        assertFalse(back.request(1700,true),"only one request until returning Home");
    }
    @Test void wakingAndReturningFromANestedPageDoNotBounceBackIntoTheScreensaver() {
        HomeBack back=new HomeBack();back.resumed(1000);
        assertFalse(back.request(1100,true),"consume the return/wake gesture");
        assertTrue(back.request(1600,true));
        back.resumed(2000);
        assertFalse(back.request(2200,true));
        assertTrue(back.request(2600,true));
    }
    @Test void aMissingPlatformHandlerKeepsHomeUsableAndAllowsALaterRetry() {
        HomeBack back=new HomeBack();back.resumed(1000);
        assertTrue(back.request(1600,true));back.failed();
        assertTrue(back.request(2600,true));
    }
}
