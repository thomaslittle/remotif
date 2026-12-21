package com.gathin.tvhome.design.widgets;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

import java.time.LocalDate;
import java.util.Locale;

public class PlaceholdersTest {
    private static final LocalDate DAY = LocalDate.of(2026, 10, 20);

    @Test
    public void replacesEveryToken() {
        assertEquals("Vol. 2026 · No. 293 · New York edition",
                Placeholders.apply("Vol. {year} · No. {dayOfYear} · {place} edition", DAY, "New York", Locale.UK));
        assertEquals("Tuesday, week 43", Placeholders.apply("{weekday}, week {week}", DAY, null, Locale.UK));
        assertEquals("20 October 2026", Placeholders.apply("{date}", DAY, null, Locale.UK));
    }

    @Test
    public void dropsTheSegmentHoldingAnUnknownPlace() {
        assertEquals("Vol. 2026 · No. 293",
                Placeholders.apply("Vol. {year} · No. {dayOfYear} · {place} edition", DAY, null, Locale.UK));
        assertEquals("Remotif · Mission control",
                Placeholders.apply("Remotif · Mission control · {place}", DAY, " ", Locale.UK));
        assertEquals("Mission control",
                Placeholders.apply("{place} · Mission control", DAY, null, Locale.UK));
        assertEquals("Weather in", Placeholders.apply("Weather in {place}", DAY, null, Locale.UK));
    }

    @Test
    public void leavesPlainTextAlone() {
        assertFalse(Placeholders.has("The Living Room"));
        assertTrue(Placeholders.has("Day {dayOfYear}"));
        assertEquals("{unknown} stays", Placeholders.apply("{unknown} stays", DAY, null, Locale.UK));
        assertEquals("", Placeholders.apply(null, DAY, null, Locale.UK));
    }

    @Test
    public void dayParts() {
        assertEquals("night", Placeholders.dayPart(4));
        assertEquals("morning", Placeholders.dayPart(5));
        assertEquals("morning", Placeholders.dayPart(11));
        assertEquals("afternoon", Placeholders.dayPart(12));
        assertEquals("evening", Placeholders.dayPart(17));
        assertEquals("evening", Placeholders.dayPart(21));
        assertEquals("night", Placeholders.dayPart(22));
        assertEquals("night", Placeholders.dayPart(0));
    }
}
