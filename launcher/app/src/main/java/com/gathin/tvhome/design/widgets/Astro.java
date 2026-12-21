package com.gathin.tvhome.design.widgets;

import java.time.Instant;
import java.time.LocalDate;
import java.time.ZoneOffset;

/**
 * Local astronomy for the moon, sun and iss widgets. Pure Java (no Android), unit tested.
 *
 * <p>The moon uses the truncated Meeus series (≈0.3° in longitude, well under a percent of
 * illumination). The sun uses the NOAA solar calculator equations, refined once at solar noon.
 */
public final class Astro {
    private Astro() {}

    private static final double RAD = Math.PI / 180.0;
    /** Days since J2000.0 (2000-01-01 12:00 TT, taken as UTC). */
    static double daysSinceJ2000(long epochMillis) {
        return epochMillis / 86_400_000.0 - 10_957.5;
    }

    static double norm360(double deg) {
        double d = deg % 360.0;
        return d < 0 ? d + 360.0 : d;
    }

    // ---- moon -----------------------------------------------------------------------------------

    /** Moon phase at an instant. */
    public static final class MoonPhase {
        /** Sun–moon elongation in degrees, 0 = new, 180 = full, 0..360 increasing with age. */
        public final double elongation;
        /** Illuminated fraction 0..1. */
        public final double illumination;
        /** True between new and full moon. */
        public final boolean waxing;
        /** Moon age in days since the last new moon (approximate, from the elongation). */
        public final double ageDays;
        public final String name;

        MoonPhase(double elongation) {
            this.elongation = elongation;
            this.illumination = (1 - Math.cos(elongation * RAD)) / 2;
            this.waxing = elongation < 180;
            this.ageDays = elongation / 360.0 * 29.530588853;
            this.name = phaseName(elongation / 360.0);
        }

        /** Rounded percentage for display; never shows 0 or 100 unless it really is. */
        public int percent() {
            int p = (int) Math.round(illumination * 100);
            if (p == 0 && illumination > 0.002) return 1;
            if (p == 100 && illumination < 0.998) return 99;
            return p;
        }
    }

    /** One synodic day as a fraction of the cycle: names are held for about ±1 day. */
    private static final double WINDOW = 1.0 / 29.530588853;

    static String phaseName(double cycle) {
        if (cycle < WINDOW || cycle > 1 - WINDOW) return "New Moon";
        if (cycle < 0.25 - WINDOW) return "Waxing Crescent";
        if (cycle <= 0.25 + WINDOW) return "First Quarter";
        if (cycle < 0.5 - WINDOW) return "Waxing Gibbous";
        if (cycle <= 0.5 + WINDOW) return "Full Moon";
        if (cycle < 0.75 - WINDOW) return "Waning Gibbous";
        if (cycle <= 0.75 + WINDOW) return "Last Quarter";
        return "Waning Crescent";
    }

    public static MoonPhase moon(long epochMillis) {
        double d = daysSinceJ2000(epochMillis);
        double sunLon = sunEclipticLongitude(d);
        // Meeus ch. 47, main periodic terms of the moon's longitude.
        double lp = 218.316 + 13.176396 * d;
        double mp = (134.963 + 13.064993 * d) * RAD;
        double ms = (357.529 + 0.98560028 * d) * RAD;
        double f = (93.272 + 13.229350 * d) * RAD;
        double dd = (297.850 + 12.190749 * d) * RAD;
        double lon = lp
                + 6.289 * Math.sin(mp)
                + 1.274 * Math.sin(2 * dd - mp)
                + 0.658 * Math.sin(2 * dd)
                + 0.214 * Math.sin(2 * mp)
                - 0.186 * Math.sin(ms)
                - 0.114 * Math.sin(2 * f)
                + 0.059 * Math.sin(2 * dd - 2 * mp)
                + 0.057 * Math.sin(2 * dd - ms - mp)
                + 0.053 * Math.sin(2 * dd + mp)
                + 0.046 * Math.sin(2 * dd - ms)
                - 0.041 * Math.sin(ms - mp)
                - 0.035 * Math.sin(dd)
                - 0.031 * Math.sin(ms + mp);
        return new MoonPhase(norm360(lon - sunLon));
    }

    /** Apparent ecliptic longitude of the sun in degrees (low precision, ≈0.01°). */
    static double sunEclipticLongitude(double d) {
        double l = 280.460 + 0.9856474 * d;
        double g = (357.528 + 0.9856003 * d) * RAD;
        return norm360(l + 1.915 * Math.sin(g) + 0.020 * Math.sin(2 * g));
    }

    /** Sub-solar point {latitude, longitude} in degrees, for the day/night terminator. */
    public static double[] subsolar(long epochMillis) {
        double d = daysSinceJ2000(epochMillis);
        double lambda = sunEclipticLongitude(d) * RAD;
        double eps = (23.439 - 0.0000004 * d) * RAD;
        double decl = Math.asin(Math.sin(eps) * Math.sin(lambda));
        double ra = Math.atan2(Math.cos(eps) * Math.sin(lambda), Math.cos(lambda)) / RAD;
        double gmst = norm360(280.46061837 + 360.98564736629 * d);
        double lon = ra - gmst;
        lon = norm360(lon + 180) - 180;
        return new double[] {decl / RAD, lon};
    }

    // ---- sun (NOAA) -----------------------------------------------------------------------------

    /** Sun events for one UTC-anchored civil date at a place. */
    public static final class SunDay {
        public static final int NORMAL = 0, POLAR_DAY = 1, POLAR_NIGHT = 2;
        public final int kind;
        /** Epoch millis; for polar days/nights rise/set are {@link Long#MIN_VALUE}. */
        public final long sunrise, sunset, noon;

        SunDay(int kind, long sunrise, long sunset, long noon) {
            this.kind = kind;
            this.sunrise = sunrise;
            this.sunset = sunset;
            this.noon = noon;
        }

        public long daylightMillis() {
            if (kind == POLAR_DAY) return 86_400_000L;
            if (kind == POLAR_NIGHT) return 0;
            return sunset - sunrise;
        }
    }

    /**
     * NOAA sunrise/sunset (upper limb with refraction, −0.833°) and solar noon. {@code date} is
     * the local civil date; {@code utcOffsetMinutes} the place's offset, used to choose the noon
     * the date refers to.
     */
    public static SunDay sun(LocalDate date, double latitude, double longitude, int utcOffsetMinutes) {
        long midnight = date.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli();
        // Mean solar noon in UTC minutes after this UTC midnight, moved by whole days so that it
        // is the noon of the place's local date.
        double base = 720 - 4 * longitude;
        double localNoon = 720 - utcOffsetMinutes;
        base += Math.round((localNoon - base) / 1440.0) * 1440;
        double noonMin = base;
        for (int i = 0; i < 2; i++) noonMin = base - solar(midnight + (long) (noonMin * 60_000))[1];
        long noon = midnight + Math.round(noonMin * 60_000);
        double cosH = cosHourAngle(solar(noon)[0], latitude);
        if (cosH > 1) return new SunDay(SunDay.POLAR_NIGHT, Long.MIN_VALUE, Long.MIN_VALUE, noon);
        if (cosH < -1) return new SunDay(SunDay.POLAR_DAY, Long.MIN_VALUE, Long.MIN_VALUE, noon);
        long rise = event(midnight, base, noonMin, -1, latitude);
        long set = event(midnight, base, noonMin, 1, latitude);
        return new SunDay(SunDay.NORMAL, rise, set, noon);
    }

    private static double cosHourAngle(double declDeg, double latitude) {
        double decl = declDeg * RAD, lat = latitude * RAD;
        return Math.cos(90.833 * RAD) / (Math.cos(lat) * Math.cos(decl)) - Math.tan(lat) * Math.tan(decl);
    }

    /** Sunrise (sign −1) or sunset (+1), iterated with the sun's state at the event itself. */
    private static long event(long midnight, double base, double noonMin, int sign, double latitude) {
        double t = noonMin;
        for (int i = 0; i < 3; i++) {
            double[] s = solar(midnight + (long) (t * 60_000));
            double cosH = Math.max(-1, Math.min(1, cosHourAngle(s[0], latitude)));
            t = base - s[1] + sign * Math.acos(cosH) / RAD * 4;
        }
        return midnight + Math.round(t * 60_000);
    }

    /** NOAA: {declination degrees, equation of time minutes} at an instant. */
    static double[] solar(long epochMillis) {
        double jd = epochMillis / 86_400_000.0 + 2_440_587.5;
        double t = (jd - 2_451_545.0) / 36_525.0;
        double l0 = norm360(280.46646 + t * (36000.76983 + t * 0.0003032));
        double m = 357.52911 + t * (35999.05029 - 0.0001537 * t);
        double e = 0.016708634 - t * (0.000042037 + 0.0000001267 * t);
        double mr = m * RAD;
        double c = Math.sin(mr) * (1.914602 - t * (0.004817 + 0.000014 * t))
                + Math.sin(2 * mr) * (0.019993 - 0.000101 * t)
                + Math.sin(3 * mr) * 0.000289;
        double trueLong = l0 + c;
        double omega = 125.04 - 1934.136 * t;
        double appLong = trueLong - 0.00569 - 0.00478 * Math.sin(omega * RAD);
        double meanObliq = 23 + (26 + (21.448 - t * (46.815 + t * (0.00059 - t * 0.001813))) / 60) / 60;
        double obliq = meanObliq + 0.00256 * Math.cos(omega * RAD);
        double decl = Math.asin(Math.sin(obliq * RAD) * Math.sin(appLong * RAD)) / RAD;
        double y = Math.tan(obliq / 2 * RAD);
        y *= y;
        double l0r = l0 * RAD;
        double eqTime = 4 / RAD * (y * Math.sin(2 * l0r) - 2 * e * Math.sin(mr)
                + 4 * e * y * Math.sin(mr) * Math.cos(2 * l0r)
                - 0.5 * y * y * Math.sin(4 * l0r) - 1.25 * e * e * Math.sin(2 * mr));
        return new double[] {decl, eqTime};
    }

    /** Solar elevation in degrees at an instant and place (no refraction). */
    public static double sunElevation(long epochMillis, double latitude, double longitude) {
        double[] s = solar(epochMillis);
        double minutesUtc = Math.floorMod(epochMillis, 86_400_000L) / 60_000.0;
        double trueSolarTime = norm360((minutesUtc + s[1] + 4 * longitude) / 4.0) * 4.0;
        double ha = trueSolarTime / 4 - 180;
        double lat = latitude * RAD, decl = s[0] * RAD;
        double cosZ = Math.sin(lat) * Math.sin(decl) + Math.cos(lat) * Math.cos(decl) * Math.cos(ha * RAD);
        return 90 - Math.acos(Math.max(-1, Math.min(1, cosZ))) / RAD;
    }

    /** Convenience for tests and widgets. */
    static Instant instant(long millis) {
        return Instant.ofEpochMilli(millis);
    }
}
