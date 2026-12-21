package com.gathin.tvhome;

import java.util.Calendar;

/** The "good morning / evening" line, shared by the home screen and the screensaver. */
final class Greeting {

    private Greeting() {
    }

    static int stringFor(int hourOfDay) {
        if (hourOfDay < 5) return R.string.good_night;
        if (hourOfDay < 12) return R.string.good_morning;
        if (hourOfDay < 17) return R.string.good_afternoon;
        if (hourOfDay < 22) return R.string.good_evening;
        return R.string.good_night;
    }

    static int now() {
        return stringFor(Calendar.getInstance().get(Calendar.HOUR_OF_DAY));
    }
}
