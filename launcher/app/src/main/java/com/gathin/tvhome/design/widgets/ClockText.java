package com.gathin.tvhome.design.widgets;

import java.text.DateFormatSymbols;
import java.time.LocalTime;
import java.util.Locale;

/** Clock strings (pure Java). 24-hour hours are zero padded; 12-hour hours are not. */
public final class ClockText {
    private ClockText() {}

    public static String hours(LocalTime t, boolean h24) {
        if (h24) return two(t.getHour());
        int h = t.getHour() % 12;
        return String.valueOf(h == 0 ? 12 : h);
    }

    public static String minutes(LocalTime t) {
        return two(t.getMinute());
    }

    public static String seconds(LocalTime t) {
        return two(t.getSecond());
    }

    public static String meridiem(LocalTime t, Locale locale) {
        String[] ampm = DateFormatSymbols.getInstance(locale).getAmPmStrings();
        return t.getHour() < 12 ? ampm[0] : ampm[1];
    }

    /** "14:05" or "2:05". */
    public static String time(LocalTime t, boolean h24) {
        return hours(t, h24) + ":" + minutes(t);
    }

    public static boolean is24(String format) {
        return !"12h".equals(format);
    }

    static String two(int v) {
        return v < 10 ? "0" + v : String.valueOf(v);
    }
}
