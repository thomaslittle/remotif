package com.gathin.tvhome.design.widgets;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;

import org.junit.Test;

import java.time.DayOfWeek;
import java.time.LocalTime;
import java.time.YearMonth;
import java.time.ZoneId;
import java.time.ZonedDateTime;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;

public class TimeMathTest {
    private static final ZoneId NY = ZoneId.of("America/New_York");

    @Test
    public void monthGridStartsOnTheChosenWeekday() {
        // October 2026 starts on a Thursday.
        int[][] monday = MonthGrid.weeks(YearMonth.of(2026, 10), DayOfWeek.MONDAY);
        assertEquals(5, monday.length);
        assertArrayEquals(new int[] {0, 0, 0, 1, 2, 3, 4}, monday[0]);
        assertArrayEquals(new int[] {26, 27, 28, 29, 30, 31, 0}, monday[4]);
        int[][] sunday = MonthGrid.weeks(YearMonth.of(2026, 10), DayOfWeek.SUNDAY);
        assertArrayEquals(new int[] {0, 0, 0, 0, 1, 2, 3}, sunday[0]);
        assertEquals(5, sunday.length);
    }

    @Test
    public void monthGridHandlesFourAndSixWeekMonths() {
        // February 2027 starts on a Monday: exactly four weeks.
        assertEquals(4, MonthGrid.weeks(YearMonth.of(2027, 2), DayOfWeek.MONDAY).length);
        // August 2026 starts on a Saturday and has 31 days: six Monday-start weeks.
        assertEquals(6, MonthGrid.weeks(YearMonth.of(2026, 8), DayOfWeek.MONDAY).length);
    }

    @Test
    public void headersAndWeekNumbers() {
        assertEquals(Arrays.asList(DayOfWeek.SUNDAY, DayOfWeek.MONDAY, DayOfWeek.TUESDAY, DayOfWeek.WEDNESDAY,
                DayOfWeek.THURSDAY, DayOfWeek.FRIDAY, DayOfWeek.SATURDAY),
                Arrays.asList(MonthGrid.header(DayOfWeek.SUNDAY)));
        YearMonth jan = YearMonth.of(2027, 1);
        int[][] weeks = MonthGrid.weeks(jan, DayOfWeek.MONDAY);
        // 1 Jan 2027 is a Friday: ISO week 53 of 2026.
        assertEquals(53, MonthGrid.weekNumber(jan, weeks[0], DayOfWeek.MONDAY));
        assertEquals(1, MonthGrid.weekNumber(jan, weeks[1], DayOfWeek.MONDAY));
        assertEquals(DayOfWeek.SUNDAY, MonthGrid.startOfWeek("sunday"));
        assertEquals(DayOfWeek.MONDAY, MonthGrid.startOfWeek("anything"));
    }

    @Test
    public void periodFractions() {
        ZonedDateTime noon = ZonedDateTime.of(2026, 10, 20, 12, 0, 0, 0, NY);
        assertEquals(0.5, PeriodProgress.fraction("day", noon), 1e-9);
        // Tuesday noon: 1.5 of 7 days into a Monday-start week.
        assertEquals(1.5 / 7, PeriodProgress.fraction("week", noon), 1e-9);
        ZonedDateTime newYear = ZonedDateTime.of(2026, 1, 1, 0, 0, 0, 0, NY);
        assertEquals(0, PeriodProgress.fraction("year", newYear), 1e-9);
        ZonedDateTime midMonth = ZonedDateTime.of(2026, 4, 16, 0, 0, 0, 0, NY);
        assertEquals(0.5, PeriodProgress.fraction("month", midMonth), 1e-9);
    }

    @Test
    public void dayFractionHonoursDaylightSaving() {
        // 8 Mar 2026 in New York has 23 hours; at 12:00 local 11 hours have passed.
        ZonedDateTime noon = ZonedDateTime.of(2026, 3, 8, 12, 0, 0, 0, NY);
        assertEquals(11.0 / 23, PeriodProgress.fraction("day", noon), 1e-9);
    }

    @Test
    public void percentAndDots() {
        assertEquals(54, PeriodProgress.percent(0.549));
        assertEquals(100, PeriodProgress.percent(1));
        assertEquals(0, PeriodProgress.percent(-0.2));
        ZonedDateTime t = ZonedDateTime.of(2026, 2, 3, 0, 0, 0, 0, NY);
        assertEquals(24, PeriodProgress.dots("day", t));
        assertEquals(7, PeriodProgress.dots("week", t));
        assertEquals(28, PeriodProgress.dots("month", t));
        assertEquals(12, PeriodProgress.dots("year", t));
    }

    @Test
    public void zonesParseLabelsAndSkipInvalidIds() {
        List<Zones.Zone> zones = Zones.parse(List.of("London=Europe/London", "Asia/Tokyo", "Nowhere=Mars/Base",
                "Los Angeles = America/Los_Angeles", "America/New_York"));
        assertEquals(4, zones.size());
        assertEquals("London", zones.get(0).label);
        assertEquals("Tokyo", zones.get(1).label);
        assertEquals("Los Angeles", zones.get(2).label);
        assertEquals(ZoneId.of("America/Los_Angeles"), zones.get(2).id);
        assertEquals("New York", zones.get(3).label);
    }

    @Test
    public void zoneDayOffset() {
        ZonedDateTime late = ZonedDateTime.of(2026, 10, 20, 22, 0, 0, 0, NY);
        assertEquals(1, Zones.dayOffset(late, ZoneId.of("Asia/Tokyo")));
        assertEquals(0, Zones.dayOffset(late, ZoneId.of("America/Los_Angeles")));
        ZonedDateTime early = ZonedDateTime.of(2026, 10, 20, 1, 0, 0, 0, NY);
        assertEquals(-1, Zones.dayOffset(early, ZoneId.of("Pacific/Honolulu")));
    }

    @Test
    public void clockText() {
        LocalTime t = LocalTime.of(9, 5, 7);
        assertEquals("09", ClockText.hours(t, true));
        assertEquals("9", ClockText.hours(t, false));
        assertEquals("12", ClockText.hours(LocalTime.MIDNIGHT, false));
        assertEquals("12", ClockText.hours(LocalTime.NOON, false));
        assertEquals("1:05", ClockText.time(LocalTime.of(13, 5), false));
        assertEquals("13:05", ClockText.time(LocalTime.of(13, 5), true));
        assertEquals("07", ClockText.seconds(t));
        assertEquals("AM", ClockText.meridiem(t, Locale.US));
        assertEquals("PM", ClockText.meridiem(LocalTime.NOON, Locale.US));
        assertEquals(false, ClockText.is24("12h"));
        assertEquals(true, ClockText.is24("24h"));
        assertEquals(true, ClockText.is24(null));
    }
}
