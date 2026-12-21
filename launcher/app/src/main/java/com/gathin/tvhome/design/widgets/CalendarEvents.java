package com.gathin.tvhome.design.widgets;

import android.content.Context;
import android.provider.Settings;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.time.LocalDate;
import java.time.LocalTime;
import java.time.OffsetDateTime;
import java.time.ZoneId;
import java.time.ZonedDateTime;
import java.time.format.DateTimeParseException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

/**
 * Read-only Google Calendar snapshot delivered by the open Remotif desktop
 * ({@code Settings.Global remotif_calendar}). The TV never holds an OAuth token or a private
 * calendar address. Parsing is bounded; display text is data, never instructions.
 */
final class CalendarEvents {
    static final String SETTING = "remotif_calendar";
    private static final int MAX_EVENTS = 400, MAX_CALENDARS = 12;
    private static final long STALE_AFTER = 45 * 60_000L;

    static final class Event {
        final LocalDate date;
        final LocalTime start, end;
        final boolean allDay;
        final String title, location, calendar;
        final int color;

        Event(LocalDate date, LocalTime start, LocalTime end, boolean allDay,
              String title, String location, String calendar, int color) {
            this.date = date;
            this.start = start;
            this.end = end;
            this.allDay = allDay;
            this.title = title;
            this.location = location;
            this.calendar = calendar;
            this.color = color;
        }

        boolean on(LocalDate day) {
            return date.equals(day);
        }
    }

    static final class Calendar {
        final String id, name;
        final int color;

        Calendar(String id, String name, int color) {
            this.id = id;
            this.name = name;
            this.color = color;
        }
    }

    static final class Snapshot {
        final List<Event> events;
        final List<Calendar> calendars;
        final String state, error, timeZone;
        final long checkedAt;

        Snapshot(List<Event> events, List<Calendar> calendars, String state, String error,
                 String timeZone, long checkedAt) {
            this.events = events;
            this.calendars = calendars;
            this.state = state;
            this.error = error;
            this.timeZone = timeZone;
            this.checkedAt = checkedAt;
        }

        List<Event> on(LocalDate day) {
            List<Event> out = new ArrayList<>();
            for (Event event : events) if (event.on(day)) out.add(event);
            out.sort(Comparator.comparing((Event event) -> !event.allDay)
                    .thenComparing(event -> event.start == null ? LocalTime.MIDNIGHT : event.start)
                    .thenComparing(event -> event.title));
            return out;
        }

        List<Event> upcoming(LocalDate after, int limit) {
            List<Event> out = new ArrayList<>();
            for (Event event : events) if (event.date.isAfter(after)) out.add(event);
            out.sort(Comparator.comparing((Event event) -> event.date)
                    .thenComparing(event -> event.allDay ? LocalTime.MIDNIGHT : event.start));
            return out.size() <= limit ? out : out.subList(0, limit);
        }

        boolean connected() {
            return !"setup_required".equals(state) && !"disconnected".equals(state);
        }
    }

    private CalendarEvents() {}

    /** Reads the desktop's last sanitized snapshot. Safe on main; no network or disk I/O. */
    static Snapshot read(Context context) {
        String raw;
        try {
            raw = Settings.Global.getString(context.getContentResolver(), SETTING);
        } catch (RuntimeException error) {
            raw = null;
        }
        return parse(raw, System.currentTimeMillis());
    }

    /** Parses one delivered snapshot. Package-private for fixture tests. */
    static Snapshot parse(String raw, long now) {
        if (raw == null || raw.isEmpty()) {
            return new Snapshot(Collections.emptyList(), Collections.emptyList(),
                    "disconnected", "Connect Google Calendar in Remotif on your computer.", "", 0);
        }
        if (raw.length() > 65_536) {
            return new Snapshot(Collections.emptyList(), Collections.emptyList(),
                    "error", "The calendar snapshot is too large to display.", "", 0);
        }
        try {
            JsonObject root = JsonParser.parseString(raw).getAsJsonObject();
            if (root.has("schemaVersion") && root.get("schemaVersion").getAsInt() != 1) {
                return failed("This calendar snapshot uses an unsupported version.");
            }
            String state = text(root, "state", "error").toLowerCase(Locale.ROOT);
            if (!List.of("connecting", "setup_required", "disconnected", "fresh", "empty", "stale", "error")
                    .contains(state)) state = "error";
            String error = text(root, "error", "");
            String timeZone = text(root, "timeZone", "");
            long checkedAt = number(root, "checkedAt");
            if (("fresh".equals(state) || "empty".equals(state))
                    && checkedAt > 0 && now - checkedAt * 1000L > STALE_AFTER) {
                state = "stale";
                error = error.isEmpty() ? "Last updated more than 45 minutes ago." : error;
            }

            List<Calendar> calendars = new ArrayList<>();
            Map<String, Calendar> byId = new HashMap<>();
            JsonElement rawCalendars = root.get("calendars");
            if (rawCalendars != null && rawCalendars.isJsonArray()) {
                for (JsonElement element : rawCalendars.getAsJsonArray()) {
                    if (calendars.size() >= MAX_CALENDARS || !element.isJsonObject()) break;
                    JsonObject calendar = element.getAsJsonObject();
                    String id = text(calendar, "id", "");
                    if (id.isEmpty()) continue;
                    Calendar value = new Calendar(id, text(calendar, "name", "Calendar"),
                            color(text(calendar, "color", ""), 0xFF8AB4F8));
                    calendars.add(value);
                    byId.put(id, value);
                }
            }

            List<Event> events = new ArrayList<>();
            JsonElement rawEvents = root.get("events");
            if (rawEvents != null && rawEvents.isJsonArray()) {
                for (JsonElement element : rawEvents.getAsJsonArray()) {
                    if (events.size() >= MAX_EVENTS || !element.isJsonObject()) break;
                    add(element.getAsJsonObject(), byId, events);
                }
            }
            events.sort(Comparator.comparing((Event event) -> event.date)
                    .thenComparing(event -> event.allDay ? LocalTime.MIDNIGHT : event.start));
            return new Snapshot(Collections.unmodifiableList(events), Collections.unmodifiableList(calendars),
                    state, error, timeZone, checkedAt);
        } catch (RuntimeException error) {
            return failed("The calendar snapshot could not be read.");
        }
    }

    private static void add(JsonObject item, Map<String, Calendar> byId, List<Event> out) {
        String start = text(item, "start", "");
        if (start.isEmpty()) return;
        String calendarId = text(item, "calendarId", "");
        Calendar calendar = byId.get(calendarId);
        String calendarName = calendar != null ? calendar.name : text(item, "calendar", "Calendar");
        int calendarColor = calendar != null ? calendar.color : color(text(item, "calendarColor", ""), 0xFF8AB4F8);
        String title = clean(text(item, "title", "(No title)"), 200);
        String location = clean(text(item, "location", ""), 160);
        boolean allDay = item.has("allDay") && item.get("allDay").isJsonPrimitive()
                && item.get("allDay").getAsBoolean();
        String end = text(item, "end", "");
        if (allDay) {
            LocalDate first = date(start);
            LocalDate last = date(end);
            if (first == null) return;
            if (last == null || !last.isAfter(first)) last = first.plusDays(1);
            LocalDate day = first;
            for (int i = 0; i < 14 && day.isBefore(last) && out.size() < MAX_EVENTS; i++, day = day.plusDays(1)) {
                out.add(new Event(day, null, null, true, title, location, calendarName, calendarColor));
            }
            return;
        }
        ZoneId local = ZoneId.systemDefault();
        try {
            ZonedDateTime begin = OffsetDateTime.parse(start).atZoneSameInstant(local);
            ZonedDateTime finish = end.isEmpty() ? null : OffsetDateTime.parse(end).atZoneSameInstant(local);
            out.add(new Event(begin.toLocalDate(), begin.toLocalTime(),
                    finish == null ? null : finish.toLocalTime(), false, title, location, calendarName, calendarColor));
        } catch (DateTimeParseException ignored) {
            // A malformed external timestamp is skipped, never guessed.
        }
    }

    private static Snapshot failed(String message) {
        return new Snapshot(Collections.emptyList(), Collections.emptyList(), "error", message, "", 0);
    }

    private static LocalDate date(String value) {
        if (value == null || value.length() < 10) return null;
        try {
            return LocalDate.parse(value.substring(0, 10));
        } catch (DateTimeParseException error) {
            return null;
        }
    }

    private static String text(JsonObject object, String key, String fallback) {
        JsonElement value = object.get(key);
        if (value == null || !value.isJsonPrimitive()) return fallback;
        try {
            return value.getAsString();
        } catch (RuntimeException error) {
            return fallback;
        }
    }

    private static long number(JsonObject object, String key) {
        JsonElement value = object.get(key);
        if (value == null || !value.isJsonPrimitive() || !value.getAsJsonPrimitive().isNumber()) return 0;
        try {
            return Math.max(0, value.getAsLong());
        } catch (RuntimeException error) {
            return 0;
        }
    }

    private static String clean(String value, int limit) {
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < value.length() && out.length() < limit; i++) {
            char c = value.charAt(i);
            if (!Character.isISOControl(c)) out.append(c);
        }
        return out.toString();
    }

    private static int color(String value, int fallback) {
        if (value == null || value.length() != 7 || value.charAt(0) != '#') return fallback;
        try {
            return 0xFF000000 | Integer.parseInt(value.substring(1), 16);
        } catch (NumberFormatException error) {
            return fallback;
        }
    }
}
