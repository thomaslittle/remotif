package com.gathin.tvhome.core.home;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import org.junit.jupiter.api.Test;

class HomeButtonTest {

    private static final String SERVICE = "dev.remotif.launcher/com.gathin.tvhome.HomeKeyService";

    @Test
    void readsTheSettingAndroidLeavesBehind() {
        assertFalse(HomeButton.isEnabled(null, SERVICE));
        assertFalse(HomeButton.isEnabled("null", SERVICE));
        assertFalse(HomeButton.isEnabled("", SERVICE));
        assertFalse(HomeButton.isEnabled("org.example.reader/.Service", SERVICE));
        assertTrue(HomeButton.isEnabled("org.example.reader/.Service:" + SERVICE, SERVICE));
        assertTrue(HomeButton.isEnabled("com.example/.Svc", "com.example/com.example.Svc"));
        assertFalse(HomeButton.isEnabled(SERVICE, "not-a-component"));
    }

    @Test
    void addsOnlyOurServiceAndKeepsEveryoneElse() {
        assertEquals(SERVICE, HomeButton.withService(null, SERVICE));
        assertEquals(SERVICE, HomeButton.withService("null", SERVICE));
        assertEquals("org.example.reader/.Service:" + SERVICE,
                HomeButton.withService("org.example.reader/.Service", SERVICE));
        String already = "org.example.reader/.Service:" + SERVICE;
        assertEquals(already, HomeButton.withService(already, SERVICE));
    }

    @Test
    void screensaverOnlyReturnsHomeWhenItStartedFromHome() {
        assertTrue(HomeButton.shouldReturnHome(true, 0, 10_000));
        assertTrue(HomeButton.shouldReturnHome(false, 9_000, 10_000));
        assertFalse(HomeButton.shouldReturnHome(false, 1_000, 10_000), "you were in another app");
        assertFalse(HomeButton.shouldReturnHome(false, 0, 10_000), "launcher never shown");
        assertFalse(HomeButton.shouldReturnHome(false, 12_000, 10_000), "paused after the dream began");
    }
}
