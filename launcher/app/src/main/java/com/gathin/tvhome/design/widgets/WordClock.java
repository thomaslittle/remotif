package com.gathin.tvhome.design.widgets;

/**
 * English word clock phrase logic, rounded to the nearest five minutes. {@link #WORDS} is the fixed
 * grid in reading order; {@link #lit} says which of them form the current phrase.
 */
public final class WordClock {
    public static final String[] WORDS = {
            "IT", "IS", "HALF", "TEN", "QUARTER", "TWENTY", "FIVE", "MINUTES", "TO", "PAST",
            "ONE", "TWO", "THREE", "FOUR", "FIVE", "SIX", "SEVEN", "EIGHT", "NINE", "TEN",
            "ELEVEN", "TWELVE", "O’CLOCK"
    };

    private static final int IT = 0, IS = 1, HALF = 2, TEN = 3, QUARTER = 4, TWENTY = 5, FIVE = 6,
            MINUTES = 7, TO = 8, PAST = 9, HOUR_ONE = 10, OCLOCK = 22;

    private WordClock() {}

    /** Lit words for a 24-hour wall time. */
    public static boolean[] lit(int hour, int minute) {
        boolean[] on = new boolean[WORDS.length];
        int rounded = (int) Math.round(minute / 5.0) * 5;
        int h = hour;
        if (rounded == 60) {
            rounded = 0;
            h++;
        }
        on[IT] = true;
        on[IS] = true;
        switch (rounded) {
            case 0 -> on[OCLOCK] = true;
            case 5, 55 -> { on[FIVE] = true; on[MINUTES] = true; }
            case 10, 50 -> { on[TEN] = true; on[MINUTES] = true; }
            case 15, 45 -> on[QUARTER] = true;
            case 20, 40 -> { on[TWENTY] = true; on[MINUTES] = true; }
            case 25, 35 -> { on[TWENTY] = true; on[FIVE] = true; on[MINUTES] = true; }
            case 30 -> on[HALF] = true;
            default -> { }
        }
        if (rounded > 0 && rounded <= 30) on[PAST] = true;
        if (rounded > 30) {
            on[TO] = true;
            h++;
        }
        int h12 = ((h % 12) + 12) % 12;
        if (h12 == 0) h12 = 12;
        on[HOUR_ONE + h12 - 1] = true;
        return on;
    }

    /** The lit words joined with spaces, e.g. "IT IS TWENTY MINUTES PAST TEN". */
    public static String phrase(int hour, int minute) {
        boolean[] on = lit(hour, minute);
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < WORDS.length; i++) {
            if (!on[i]) continue;
            if (out.length() > 0) out.append(' ');
            out.append(WORDS[i]);
        }
        return out.toString();
    }
}
