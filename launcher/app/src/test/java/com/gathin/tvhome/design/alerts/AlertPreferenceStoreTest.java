package com.gathin.tvhome.design.alerts;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import com.gathin.tvhome.core.alerts.AlertPreferences;

import org.junit.Test;

public final class AlertPreferenceStoreTest {
    private static final class MemoryState implements AlertPreferenceStore.State {
        String value;

        @Override public String read() {
            return value;
        }

        @Override public boolean write(String next) {
            value = next;
            return true;
        }
    }

    @Test public void defaultsToMasterOff() {
        AlertPreferenceStore.Snapshot snapshot = AlertPreferenceStore.read(new MemoryState());
        assertEquals(0, snapshot.revision());
        assertFalse(snapshot.preferences().enabled);
        assertFalse(snapshot.preferences().soundEnabled);
        assertEquals("top_right", snapshot.preferences().position);
        assertEquals(6, snapshot.preferences().durationSeconds);
    }

    @Test public void staleWriterIsRejectedAndSeesCurrent() {
        MemoryState state = new MemoryState();
        AlertPreferences on = AlertPreferences.parse("{\"enabled\":true,\"durationSeconds\":8}");
        AlertPreferenceStore.Result first = AlertPreferenceStore.compareAndSet(state, 0, on);
        assertTrue(first.ok());
        assertEquals(1, first.current().revision());

        AlertPreferenceStore.Result stale = AlertPreferenceStore.compareAndSet(state, 0,
                AlertPreferences.parse("{\"enabled\":false}"));
        assertFalse(stale.ok());
        assertEquals(1, stale.current().revision());
        assertTrue(stale.current().preferences().enabled);
        assertEquals(8, stale.current().preferences().durationSeconds);
        assertTrue(stale.message().contains("changed elsewhere"));
    }

    @Test public void corruptStateReseedsMasterOff() {
        MemoryState state = new MemoryState();
        state.value = "{\"revision\":1,\"preferences\":{\"enabled\":true},\"extra\":1}";
        AlertPreferenceStore.Snapshot snapshot = AlertPreferenceStore.read(state);
        assertEquals(0, snapshot.revision());
        assertFalse(snapshot.preferences().enabled);
    }

    @Test public void canonicalPolicySurvivesOneCheckedWrite() {
        MemoryState state = new MemoryState();
        AlertPreferences next = AlertPreferences.parse("{\"enabled\":true,\"enabledKinds\":[\"sunset\"],"
                + "\"position\":\"bottom_left\",\"durationSeconds\":4,\"soundEnabled\":false,"
                + "\"quietHours\":{\"enabled\":true,\"start\":\"22:00\",\"end\":\"07:00\",\"zone\":\"UTC\"}}");
        AlertPreferenceStore.Result result = AlertPreferenceStore.compareAndSet(state, 0, next);
        assertTrue(result.ok());
        AlertPreferenceStore.Snapshot saved = AlertPreferenceStore.read(state);
        assertEquals(1, saved.revision());
        assertEquals(next.toJson(), saved.preferences().toJson());
        assertTrue(saved.preferences().isQuiet(
                java.time.ZonedDateTime.of(2026, 10, 30, 1, 0, 0, 0, java.time.ZoneOffset.UTC)
                        .toInstant().toEpochMilli()));
        assertFalse(saved.preferences().isQuiet(
                java.time.ZonedDateTime.of(2026, 10, 30, 12, 0, 0, 0, java.time.ZoneOffset.UTC)
                        .toInstant().toEpochMilli()));
    }

    @Test public void failedWriteLeavesThePreviousValue() {
        AlertPreferenceStore.State refusing = new AlertPreferenceStore.State() {
            String value;
            @Override public String read() { return value; }
            @Override public boolean write(String next) {
                if (value == null) { value = next; return true; }
                return false;
            }
        };
        assertTrue(AlertPreferenceStore.compareAndSet(refusing, 0,
                AlertPreferences.parse("{\"enabled\":true}")).ok());
        AlertPreferenceStore.Result rejected = AlertPreferenceStore.compareAndSet(refusing, 1,
                AlertPreferences.parse("{\"enabled\":false,\"durationSeconds\":4}"));
        assertFalse(rejected.ok());
        assertEquals(1, AlertPreferenceStore.read(refusing).revision());
        assertTrue(AlertPreferenceStore.read(refusing).preferences().enabled);
    }
}
