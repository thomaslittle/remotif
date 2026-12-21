package com.gathin.tvhome.design.widgets;

import java.time.DayOfWeek;
import java.time.Duration;
import java.time.LocalDate;
import java.time.ZonedDateTime;
import java.time.temporal.TemporalAdjusters;

/** How far through the current day/week/month/year a moment is (pure Java, DST aware). */
public final class PeriodProgress {
    private PeriodProgress() {}

    public static double fraction(String kind, ZonedDateTime now) {
        LocalDate today = now.toLocalDate();
        LocalDate start;
        LocalDate end;
        switch (kind == null ? "day" : kind) {
            case "week" -> {
                start = today.with(TemporalAdjusters.previousOrSame(DayOfWeek.MONDAY));
                end = start.plusWeeks(1);
            }
            case "month" -> {
                start = today.withDayOfMonth(1);
                end = start.plusMonths(1);
            }
            case "year" -> {
                start = today.withDayOfYear(1);
                end = start.plusYears(1);
            }
            default -> {
                start = today;
                end = today.plusDays(1);
            }
        }
        ZonedDateTime from = start.atStartOfDay(now.getZone());
        ZonedDateTime to = end.atStartOfDay(now.getZone());
        double total = Duration.between(from, to).toMillis();
        double done = Duration.between(from, now).toMillis();
        return total <= 0 ? 0 : Math.max(0, Math.min(1, done / total));
    }

    /** Whole percent, floored so 100 % only shows at the very end. */
    public static int percent(double fraction) {
        return (int) Math.max(0, Math.min(100, Math.floor(fraction * 100 + 1e-9)));
    }

    /** Dot count for the {@code dots} style: hours, weekdays, days of the month, months. */
    public static int dots(String kind, ZonedDateTime now) {
        return switch (kind == null ? "day" : kind) {
            case "week" -> 7;
            case "month" -> now.toLocalDate().lengthOfMonth();
            case "year" -> 12;
            default -> 24;
        };
    }
}
