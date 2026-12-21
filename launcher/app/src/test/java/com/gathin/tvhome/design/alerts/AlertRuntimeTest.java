package com.gathin.tvhome.design.alerts;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;

import com.gathin.tvhome.core.alerts.AlertEngine;
import com.gathin.tvhome.core.alerts.AlertEvent;
import com.gathin.tvhome.core.alerts.AlertLedger;
import com.gathin.tvhome.core.alerts.AlertPreferences;

import org.junit.Test;

import java.util.ArrayList;
import java.util.List;

public final class AlertRuntimeTest {
    private static final class FakeScheduler implements AlertRuntime.Scheduler {
        long wall = 1_700_000_000_000L;
        long mono = 1_000;
        final List<Object[]> tasks = new ArrayList<>();

        @Override public long wallMs() { return wall; }
        @Override public long monoMs() { return mono; }

        @Override public void postDelayed(Runnable task, long delayMs) {
            tasks.add(new Object[] {task, mono + delayMs});
        }

        @Override public void cancel(Runnable task) {
            tasks.removeIf(pending -> pending[0] == task);
        }

        void advance(long ms) {
            mono += ms;
            wall += ms;
            boolean ran;
            do {
                ran = false;
                for (Object[] pending : new ArrayList<>(tasks)) {
                    if ((long) pending[1] <= mono) {
                        tasks.remove(pending);
                        ((Runnable) pending[0]).run();
                        ran = true;
                    }
                }
            } while (ran);
        }
    }

    private static final class FakeLayer implements AlertRuntime.Layer {
        final List<AlertEvent> shows = new ArrayList<>();
        final List<Runnable> completions = new ArrayList<>();
        int clears;

        @Override public void show(AlertEvent event, AlertPreferences preferences, Runnable onFinished) {
            shows.add(event);
            completions.add(onFinished);
        }

        @Override public void clear() {
            clears++;
        }

        void finishCurrent() {
            if (!completions.isEmpty()) completions.get(completions.size() - 1).run();
        }
    }

    private static final class MemoryStore implements AlertRuntime.LedgerStore {
        String value;
        int writes;

        @Override public String read() { return value; }
        @Override public void write(String json) { value = json; writes++; }
    }

    private static AlertPreferences enabled() {
        return AlertPreferences.parse("{\"enabled\":true}");
    }

    private static AlertRuntime runtime(AlertPreferences preferences, FakeLayer layer,
                                        FakeScheduler scheduler, MemoryStore store) {
        AlertLedger ledger = new AlertLedger();
        ledger.markSeeded();
        return new AlertRuntime(preferences, ledger, layer, scheduler, store);
    }

    private static AlertEvent event(String key, long at) {
        return event("binding", key, at);
    }

    private static AlertEvent event(String binding, String key, long at) {
        return new AlertEvent("test", binding, AlertEvent.SUNSET, key, at, at, at + 120_000,
                2, "Title", "Body", null);
    }

    @Test public void masterOffDropsEveryOffer() {
        FakeLayer layer = new FakeLayer();
        FakeScheduler scheduler = new FakeScheduler();
        AlertRuntime runtime = runtime(AlertPreferences.parse("{}"), layer, scheduler, new MemoryStore());
        runtime.start();
        assertEquals(AlertEngine.OfferResult.DISABLED, runtime.offer(event("a", scheduler.wallMs())));
        assertEquals(0, layer.shows.size());
        assertTrue(scheduler.tasks.isEmpty());
    }

    @Test public void secondSurfaceTakesTheOnlyLease() {
        FakeLayer first = new FakeLayer(), second = new FakeLayer();
        FakeScheduler scheduler = new FakeScheduler();
        AlertRuntime a = runtime(enabled(), first, scheduler, new MemoryStore());
        AlertRuntime b = runtime(enabled(), second, scheduler, new MemoryStore());
        a.start();
        assertEquals(AlertEngine.OfferResult.ACCEPTED, a.offer(event("a", scheduler.wallMs())));
        assertEquals(1, first.shows.size());

        b.start();
        assertEquals(1, first.clears);
        assertEquals(AlertEngine.OfferResult.HIDDEN, a.offer(event("b", scheduler.wallMs())));
        assertEquals(0, second.shows.size());
        assertEquals(AlertEngine.OfferResult.ACCEPTED, b.offer(event("c", scheduler.wallMs())));
        assertEquals(1, second.shows.size());
    }

    @Test public void lateLayerCallbackAfterStopIsIgnored() {
        FakeLayer layer = new FakeLayer();
        FakeScheduler scheduler = new FakeScheduler();
        AlertRuntime runtime = runtime(enabled(), layer, scheduler, new MemoryStore());
        runtime.start();
        runtime.offer(event("a", scheduler.wallMs()));
        Runnable late = layer.completions.get(0);
        assertNotNull(late);

        runtime.stop();
        late.run();
        assertEquals(1, layer.shows.size());
        assertEquals(AlertEngine.OfferResult.HIDDEN, runtime.offer(event("b", scheduler.wallMs())));
        assertTrue(scheduler.tasks.isEmpty());
    }

    @Test public void previewDoesNotEnterTheLedger() {
        FakeLayer layer = new FakeLayer();
        FakeScheduler scheduler = new FakeScheduler();
        MemoryStore store = new MemoryStore();
        AlertRuntime runtime = runtime(enabled(), layer, scheduler, store);
        runtime.start();

        AlertEvent synthetic = event("same-key", scheduler.wallMs());
        runtime.preview(synthetic);
        assertEquals(1, layer.shows.size());
        assertEquals(0, store.writes);

        assertEquals(AlertEngine.OfferResult.ACCEPTED, runtime.offer(synthetic));
        assertEquals(2, layer.shows.size());
        assertEquals(AlertEngine.OfferResult.DUPLICATE, runtime.offer(synthetic));
        assertEquals(2, layer.shows.size());
    }

    @Test public void unknownUsageIdentityNeverAlerts() {
        FakeLayer layer = new FakeLayer();
        FakeScheduler scheduler = new FakeScheduler();
        AlertRuntime runtime = runtime(enabled(), layer, scheduler, new MemoryStore());
        runtime.start();

        long seconds = scheduler.wallMs() / 1000;
        long reset = seconds + 3_600;
        runtime.observeAllowance(snapshot(seconds, 99, null, reset), scheduler.wallMs(), scheduler.monoMs());
        scheduler.advance(1_000);
        runtime.observeAllowance(snapshot(seconds + 1, 100, null, reset), scheduler.wallMs(), scheduler.monoMs());
        assertEquals(0, layer.shows.size());

        scheduler.advance(1_000);
        runtime.observeAllowance(snapshot(scheduler.wallMs() / 1000, 99, "opaque-generation", reset),
                scheduler.wallMs(), scheduler.monoMs());
        scheduler.advance(1_000);
        runtime.observeAllowance(snapshot(scheduler.wallMs() / 1000, 100, "opaque-generation", reset),
                scheduler.wallMs(), scheduler.monoMs());
        assertEquals(1, layer.shows.size());
        assertEquals(AlertEvent.ALLOWANCE_EXHAUSTED, layer.shows.get(0).kind);
    }

    @Test public void disablingClearsTheVisibleBanner() {
        FakeLayer layer = new FakeLayer();
        FakeScheduler scheduler = new FakeScheduler();
        AlertRuntime runtime = runtime(enabled(), layer, scheduler, new MemoryStore());
        runtime.start();
        runtime.offer(event("a", scheduler.wallMs()));
        assertEquals(1, layer.shows.size());

        runtime.updatePreferences(AlertPreferences.parse("{}"));
        assertEquals(1, layer.clears);
        assertEquals(AlertEngine.OfferResult.DISABLED, runtime.offer(event("b", scheduler.wallMs())));
        assertEquals(1, layer.shows.size());
    }

    @Test public void finishedBannerSchedulesTheNextOneAfterHoldOff() {
        FakeLayer layer = new FakeLayer();
        FakeScheduler scheduler = new FakeScheduler();
        AlertRuntime runtime = runtime(enabled(), layer, scheduler, new MemoryStore());
        runtime.start();
        runtime.offer(event("one", "a", scheduler.wallMs()));
        runtime.offer(event("two", "b", scheduler.wallMs()));
        assertEquals(1, layer.shows.size());
        assertEquals(1, runtime.waitingCount());

        layer.finishCurrent();
        assertEquals(1, layer.shows.size());
        scheduler.advance(10_000);
        assertEquals(2, layer.shows.size());
    }

    private static String snapshot(long seconds, double used, String generation, long reset) {
        String identity = generation == null ? "" : ",\"generation\":\"" + generation + "\"";
        return "{\"schemaVersion\":1,\"fetchedAt\":" + seconds + ","
                + "\"codex\":{\"selection\":\"primary_connection\"" + identity + ","
                + "\"session\":{\"state\":\"fresh\",\"usedPercent\":" + used
                + ",\"observedAt\":" + seconds + ",\"resetsAt\":" + reset + "}}}";
    }
}
