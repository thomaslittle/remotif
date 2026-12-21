package com.gathin.tvhome.design.widgets;

import java.time.DayOfWeek;
import java.time.LocalDate;
import java.time.YearMonth;
import java.time.temporal.WeekFields;

/** Month calendar arithmetic (pure Java). */
public final class MonthGrid {
    private MonthGrid() {}

    /** Weeks of the month, seven columns from {@code first}; 0 marks a day of another month. */
    public static int[][] weeks(YearMonth month, DayOfWeek first) {
        int lead = (month.atDay(1).getDayOfWeek().getValue() - first.getValue() + 7) % 7;
        int days = month.lengthOfMonth();
        int rows = (lead + days + 6) / 7;
        int[][] grid = new int[rows][7];
        for (int day = 1; day <= days; day++) {
            int cell = lead + day - 1;
            grid[cell / 7][cell % 7] = day;
        }
        return grid;
    }

    /** Column headers in order, starting at {@code first}. */
    public static DayOfWeek[] header(DayOfWeek first) {
        DayOfWeek[] out = new DayOfWeek[7];
        for (int i = 0; i < 7; i++) out[i] = first.plus(i);
        return out;
    }

    /** Week number of a grid row: ISO for Monday starts, US (Sunday start) otherwise. */
    public static int weekNumber(YearMonth month, int[] row, DayOfWeek first) {
        int day = 0;
        for (int d : row) {
            if (d > 0) {
                day = d;
                break;
            }
        }
        if (day == 0) return 0;
        LocalDate date = month.atDay(day);
        WeekFields fields = first == DayOfWeek.MONDAY ? WeekFields.ISO : WeekFields.SUNDAY_START;
        return date.get(fields.weekOfWeekBasedYear());
    }

    public static DayOfWeek startOfWeek(String name) {
        return "sunday".equalsIgnoreCase(name) ? DayOfWeek.SUNDAY : DayOfWeek.MONDAY;
    }
}
