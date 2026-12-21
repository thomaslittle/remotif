package com.gathin.tvhome.design;

/**
 * The {@code sky} source: a time-of-day gradient chosen by the sun's elevation at the design's
 * place. Solar position follows NOAA's spreadsheet equations (good to a fraction of a degree,
 * plenty for a backdrop). Plain Java so both are tested on the JVM.
 */
public final class Sky {

    /** Palette keys: elevation in degrees, then top, middle and horizon colors (ARGB). */
    private static final double[] ELEVATIONS = {-18, -12, -7, -3, 1, 6, 14, 30, 55};
    private static final int[][] PALETTES = {
            {0xFF04050C, 0xFF080B1C, 0xFF0E1430},   // night
            {0xFF070B22, 0xFF121A40, 0xFF242C5A},   // astronomical twilight
            {0xFF141C48, 0xFF33306A, 0xFF6E4A7E},   // nautical: indigo over violet
            {0xFF233A78, 0xFF7A5788, 0xFFE0846E},   // civil: rose horizon
            {0xFF3A64A8, 0xFFC98A86, 0xFFFFB477},   // sunrise / sunset
            {0xFF4D86C8, 0xFFB9B4C4, 0xFFFFD49A},   // golden hour
            {0xFF3F7FCC, 0xFF86B4E2, 0xFFE4E6E2},   // morning / late afternoon
            {0xFF2F6FC6, 0xFF6EA6E2, 0xFFC6DFF4},   // day
            {0xFF2462BE, 0xFF5B98DE, 0xFFB2D4F4},   // high sun
    };

    private Sky() {}

    /** Sun elevation above the horizon in degrees (negative below) at a UTC instant. */
    public static double elevation(double latitude, double longitude, long epochMs) {
        double julianDay = epochMs / 86_400_000.0 + 2440587.5;
        double t = (julianDay - 2451545.0) / 36525.0;
        double meanLong = mod(280.46646 + t * (36000.76983 + t * 0.0003032), 360);
        double meanAnomaly = 357.52911 + t * (35999.05029 - 0.0001537 * t);
        double eccentricity = 0.016708634 - t * (0.000042037 + 0.0000001267 * t);
        double m = Math.toRadians(meanAnomaly);
        double center = Math.sin(m) * (1.914602 - t * (0.004817 + 0.000014 * t))
                + Math.sin(2 * m) * (0.019993 - 0.000101 * t)
                + Math.sin(3 * m) * 0.000289;
        double omega = Math.toRadians(125.04 - 1934.136 * t);
        double apparentLong = Math.toRadians(meanLong + center - 0.00569 - 0.00478 * Math.sin(omega));
        double meanObliquity = 23 + (26 + (21.448 - t * (46.815 + t * (0.00059 - t * 0.001813))) / 60) / 60;
        double obliquity = Math.toRadians(meanObliquity + 0.00256 * Math.cos(omega));
        double declination = Math.asin(Math.sin(obliquity) * Math.sin(apparentLong));

        double y = Math.pow(Math.tan(obliquity / 2), 2);
        double l0 = Math.toRadians(meanLong);
        double equationOfTime = 4 * Math.toDegrees(y * Math.sin(2 * l0)
                - 2 * eccentricity * Math.sin(m)
                + 4 * eccentricity * y * Math.sin(m) * Math.cos(2 * l0)
                - 0.5 * y * y * Math.sin(4 * l0)
                - 1.25 * eccentricity * eccentricity * Math.sin(2 * m));

        double utcMinutes = mod(epochMs / 60_000.0, 1440);
        double trueSolarTime = mod(utcMinutes + equationOfTime + 4 * longitude, 1440);
        double hourAngle = Math.toRadians(trueSolarTime / 4 - 180);
        double lat = Math.toRadians(latitude);
        double cosZenith = Math.sin(lat) * Math.sin(declination)
                + Math.cos(lat) * Math.cos(declination) * Math.cos(hourAngle);
        double zenith = Math.toDegrees(Math.acos(Math.max(-1, Math.min(1, cosZenith))));
        return 90 - zenith;
    }

    /** Top, middle and horizon colors for a sun elevation, interpolated between the keys. */
    public static int[] palette(double elevation) {
        if (Double.isNaN(elevation) || elevation <= ELEVATIONS[0]) return PALETTES[0].clone();
        int last = ELEVATIONS.length - 1;
        if (elevation >= ELEVATIONS[last]) return PALETTES[last].clone();
        int i = 0;
        while (elevation > ELEVATIONS[i + 1]) i++;
        double span = ELEVATIONS[i + 1] - ELEVATIONS[i];
        float t = (float) smooth((elevation - ELEVATIONS[i]) / span);
        int[] out = new int[3];
        for (int c = 0; c < 3; c++) out[c] = Colors.lerp(PALETTES[i][c], PALETTES[i + 1][c], t);
        return out;
    }

    /** Smoothstep keeps each band's hue steady for a while before it drifts into the next. */
    private static double smooth(double t) {
        return t * t * (3 - 2 * t);
    }

    private static double mod(double value, double by) {
        double r = value % by;
        return r < 0 ? r + by : r;
    }
}
