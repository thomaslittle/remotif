package com.gathin.tvhome.design.performance;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import org.junit.jupiter.api.Test;

public final class FrameWindowTest {
    @Test public void boundedWindowReportsCadenceAndJank() {
        FrameWindow window = new FrameWindow(8);
        long ns = 1_000_000_000L;
        for (int i = 0; i < 12; i++) window.add((16 + i) * 1_000_000L);
        assertEquals(8, window.count(), "old samples fall out of the bounded ring");
        FrameWindow.Stats stats = window.stats(20_000_000L);
        assertTrue(stats.p50 >= 19_000_000L && stats.p50 <= 25_000_000L);
        assertTrue(stats.p99 >= stats.p95 && stats.p95 >= stats.p50);
        assertTrue(stats.jank > 0);
        assertTrue(stats.mean > 0);
    }

    @Test public void emptyWindowHasNoInventedFrameRate() {
        FrameWindow.Stats stats = new FrameWindow(4).stats(16_700_000L);
        assertEquals(0, stats.p50);
        assertEquals(0, stats.jank);
    }
}
