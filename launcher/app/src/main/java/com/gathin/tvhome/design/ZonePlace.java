package com.gathin.tvhome.design;

import java.util.HashMap;
import java.util.Map;

/**
 * Last-resort weather location (docs/designs.md "Backgrounds and sources", {@code location}): the
 * main city of the TV's IANA time zone, so a design's weather widgets work out of the box without
 * a location in the design or the live Home settings. It is approximate by nature (a zone spans
 * hundreds of kilometres); a design {@code location} or the Home weather setting always wins.
 * Plain Java, so it is JVM-tested.
 */
final class ZonePlace {
    /** Latitude, longitude and display name of one zone's city. */
    static final class City {
        final double latitude, longitude;
        final String name;

        City(double latitude, double longitude, String name) {
            this.latitude = latitude;
            this.longitude = longitude;
            this.name = name;
        }
    }

    private static final Map<String, City> CITIES = new HashMap<>();

    private static void add(String zone, double lat, double lon, String name) {
        CITIES.put(zone, new City(lat, lon, name));
    }

    static {
        add("America/New_York", 40.7128, -74.0060, "New York");
        add("America/Detroit", 42.3314, -83.0458, "Detroit");
        add("America/Toronto", 43.6532, -79.3832, "Toronto");
        add("America/Chicago", 41.8781, -87.6298, "Chicago");
        add("America/Denver", 39.7392, -104.9903, "Denver");
        add("America/Phoenix", 33.4484, -112.0740, "Phoenix");
        add("America/Los_Angeles", 34.0522, -118.2437, "Los Angeles");
        add("America/Vancouver", 49.2827, -123.1207, "Vancouver");
        add("America/Anchorage", 61.2181, -149.9003, "Anchorage");
        add("Pacific/Honolulu", 21.3069, -157.8583, "Honolulu");
        add("America/Halifax", 44.6488, -63.5752, "Halifax");
        add("America/Mexico_City", 19.4326, -99.1332, "Mexico City");
        add("America/Bogota", 4.7110, -74.0721, "Bogotá");
        add("America/Lima", -12.0464, -77.0428, "Lima");
        add("America/Santiago", -33.4489, -70.6693, "Santiago");
        add("America/Sao_Paulo", -23.5505, -46.6333, "São Paulo");
        add("America/Argentina/Buenos_Aires", -34.6037, -58.3816, "Buenos Aires");
        add("Europe/London", 51.5074, -0.1278, "London");
        add("Europe/Dublin", 53.3498, -6.2603, "Dublin");
        add("Europe/Lisbon", 38.7223, -9.1393, "Lisbon");
        add("Europe/Madrid", 40.4168, -3.7038, "Madrid");
        add("Europe/Paris", 48.8566, 2.3522, "Paris");
        add("Europe/Brussels", 50.8503, 4.3517, "Brussels");
        add("Europe/Amsterdam", 52.3676, 4.9041, "Amsterdam");
        add("Europe/Berlin", 52.5200, 13.4050, "Berlin");
        add("Europe/Zurich", 47.3769, 8.5417, "Zurich");
        add("Europe/Rome", 41.9028, 12.4964, "Rome");
        add("Europe/Vienna", 48.2082, 16.3738, "Vienna");
        add("Europe/Prague", 50.0755, 14.4378, "Prague");
        add("Europe/Warsaw", 52.2297, 21.0122, "Warsaw");
        add("Europe/Stockholm", 59.3293, 18.0686, "Stockholm");
        add("Europe/Oslo", 59.9139, 10.7522, "Oslo");
        add("Europe/Copenhagen", 55.6761, 12.5683, "Copenhagen");
        add("Europe/Helsinki", 60.1699, 24.9384, "Helsinki");
        add("Europe/Athens", 37.9838, 23.7275, "Athens");
        add("Europe/Istanbul", 41.0082, 28.9784, "Istanbul");
        add("Europe/Kyiv", 50.4501, 30.5234, "Kyiv");
        add("Europe/Kiev", 50.4501, 30.5234, "Kyiv");
        add("Europe/Moscow", 55.7558, 37.6173, "Moscow");
        add("Africa/Cairo", 30.0444, 31.2357, "Cairo");
        add("Africa/Lagos", 6.5244, 3.3792, "Lagos");
        add("Africa/Nairobi", -1.2921, 36.8219, "Nairobi");
        add("Africa/Johannesburg", -26.2041, 28.0473, "Johannesburg");
        add("Asia/Dubai", 25.2048, 55.2708, "Dubai");
        add("Asia/Riyadh", 24.7136, 46.6753, "Riyadh");
        add("Asia/Tehran", 35.6892, 51.3890, "Tehran");
        add("Asia/Karachi", 24.8607, 67.0011, "Karachi");
        add("Asia/Kolkata", 28.6139, 77.2090, "New Delhi");
        add("Asia/Calcutta", 28.6139, 77.2090, "New Delhi");
        add("Asia/Dhaka", 23.8103, 90.4125, "Dhaka");
        add("Asia/Bangkok", 13.7563, 100.5018, "Bangkok");
        add("Asia/Jakarta", -6.2088, 106.8456, "Jakarta");
        add("Asia/Singapore", 1.3521, 103.8198, "Singapore");
        add("Asia/Kuala_Lumpur", 3.1390, 101.6869, "Kuala Lumpur");
        add("Asia/Manila", 14.5995, 120.9842, "Manila");
        add("Asia/Hong_Kong", 22.3193, 114.1694, "Hong Kong");
        add("Asia/Shanghai", 31.2304, 121.4737, "Shanghai");
        add("Asia/Taipei", 25.0330, 121.5654, "Taipei");
        add("Asia/Seoul", 37.5665, 126.9780, "Seoul");
        add("Asia/Tokyo", 35.6762, 139.6503, "Tokyo");
        add("Australia/Perth", -31.9505, 115.8605, "Perth");
        add("Australia/Adelaide", -34.9285, 138.6007, "Adelaide");
        add("Australia/Brisbane", -27.4698, 153.0251, "Brisbane");
        add("Australia/Sydney", -33.8688, 151.2093, "Sydney");
        add("Australia/Melbourne", -37.8136, 144.9631, "Melbourne");
        add("Pacific/Auckland", -36.8485, 174.7633, "Auckland");
    }

    private ZonePlace() {}

    /** The city for an IANA zone id, or null when the zone is not listed. */
    static City forZone(String zone) {
        return zone == null ? null : CITIES.get(zone);
    }
}
