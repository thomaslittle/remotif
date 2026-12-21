package com.gathin.tvhome.design.widgets;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

import java.time.LocalDate;
import java.time.OffsetDateTime;
import java.time.ZoneId;
import java.util.List;

public class CalendarEventsTest {
    private static final String SNAPSHOT = "{\"schemaVersion\":1,\"source\":\"google_calendar\","
            + "\"state\":\"fresh\",\"checkedAt\":1793263000,\"timeZone\":\"America/New_York\","
            + "\"calendars\":[{\"id\":\"primary\",\"name\":\"Personal\",\"color\":\"#4285F4\"}],"
            + "\"events\":["
            + "{\"id\":\"timed\",\"calendarId\":\"primary\",\"calendar\":\"Personal\","
            + "\"calendarColor\":\"#4285F4\",\"title\":\"Dinner\",\"location\":\"Home\","
            + "\"start\":\"2026-10-29T19:00:00-04:00\",\"end\":\"2026-10-29T20:00:00-04:00\",\"allDay\":false},"
            + "{\"id\":\"allday\",\"calendarId\":\"primary\",\"calendar\":\"Personal\","
            + "\"calendarColor\":\"#4285F4\",\"title\":\"Trip\",\"location\":\"\","
            + "\"start\":\"2026-10-30\",\"end\":\"2026-11-01\",\"allDay\":true}]}";

    @Test
    public void parsesMultipleCalendarsAllDayAndTimedEvents() {
        CalendarEvents.Snapshot snapshot = CalendarEvents.parse(SNAPSHOT, 1_793_263_000_000L);
        assertEquals("fresh", snapshot.state);
        assertEquals(1, snapshot.calendars.size());
        assertEquals("Personal", snapshot.calendars.get(0).name);
        assertEquals(0xFF4285F4, snapshot.calendars.get(0).color);

        LocalDate timedDate = OffsetDateTime.parse("2026-10-29T19:00:00-04:00")
                .atZoneSameInstant(ZoneId.systemDefault()).toLocalDate();
        List<CalendarEvents.Event> timed = snapshot.on(timedDate);
        assertEquals(1, timed.size());
        assertEquals("Dinner", timed.get(0).title);
        assertEquals("Home", timed.get(0).location);
        assertFalse(timed.get(0).allDay);
        assertNotNull(timed.get(0).start);

        assertEquals(1, snapshot.on(LocalDate.of(2026, 10, 30)).size());
        assertTrue(snapshot.on(LocalDate.of(2026, 10, 30)).get(0).allDay);
        assertEquals(1, snapshot.on(LocalDate.of(2026, 10, 31)).size());
        assertTrue(snapshot.on(LocalDate.of(2026, 11, 1)).isEmpty());
    }

    @Test
    public void setupRequiredIsHonestAndNotConnected() {
        CalendarEvents.Snapshot snapshot = CalendarEvents.parse(
                "{\"schemaVersion\":1,\"source\":\"google_calendar\",\"state\":\"setup_required\","
                        + "\"checkedAt\":1,\"timeZone\":\"\",\"calendars\":[],\"events\":[]}", 2_000L);
        assertEquals("setup_required", snapshot.state);
        assertFalse(snapshot.connected());
        assertTrue(snapshot.events.isEmpty());
    }

    @Test
    public void oldFreshSnapshotsBecomeStaleWithoutInventingEvents() {
        CalendarEvents.Snapshot snapshot = CalendarEvents.parse(SNAPSHOT, 1_793_263_000_000L + 50 * 60_000L);
        assertEquals("stale", snapshot.state);
        assertEquals(3, snapshot.events.size());
        assertTrue(snapshot.error.contains("45 minutes"));
    }

    @Test
    public void malformedSnapshotsAreAnExplicitError() {
        CalendarEvents.Snapshot snapshot = CalendarEvents.parse("{", 1_000L);
        assertEquals("error", snapshot.state);
        assertTrue(snapshot.events.isEmpty());
    }
}
