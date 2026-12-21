package com.gathin.tvhome.design.widgets;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.net.URI;
import java.text.NumberFormat;
import java.time.OffsetDateTime;
import java.time.ZonedDateTime;
import java.time.format.DateTimeFormatter;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;
import java.util.Locale;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Parsers and editorial helpers for the feed widgets (onthisday, headlines, quakes, iss).
 * Pure Java (Gson + JDK only), unit tested against trimmed real responses.
 */
public final class Feeds {
    private Feeds() {}

    // ---- shared text helpers --------------------------------------------------------------------

    private static final Pattern TAG = Pattern.compile("<[^>]*>");
    private static final Pattern SPACE = Pattern.compile("\\s+");
    private static final Pattern ENTITY = Pattern.compile("&(#x[0-9a-fA-F]+|#[0-9]+|[a-zA-Z]+);");

    /** Strips markup, decodes entities and collapses whitespace. Null-safe. */
    public static String clean(String s) {
        if (s == null) return "";
        String t = TAG.matcher(s).replaceAll(" ");
        t = decodeEntities(t);
        return SPACE.matcher(t).replaceAll(" ").trim();
    }

    static String decodeEntities(String s) {
        if (s.indexOf('&') < 0) return s;
        Matcher m = ENTITY.matcher(s);
        // Matcher StringBuilder overloads require API 34; this parser also runs on Android 12.
        StringBuffer out = new StringBuffer();
        while (m.find()) {
            String e = m.group(1);
            String rep;
            try {
                if (e.startsWith("#x")) rep = new String(Character.toChars(Integer.parseInt(e.substring(2), 16)));
                else if (e.startsWith("#")) rep = new String(Character.toChars(Integer.parseInt(e.substring(1))));
                else rep = switch (e) {
                    case "amp" -> "&";
                    case "lt" -> "<";
                    case "gt" -> ">";
                    case "quot" -> "\"";
                    case "apos" -> "'";
                    case "nbsp" -> " ";
                    case "ndash" -> "–";
                    case "mdash" -> "—";
                    case "hellip" -> "…";
                    case "lsquo" -> "‘";
                    case "rsquo" -> "’";
                    case "ldquo" -> "“";
                    case "rdquo" -> "”";
                    default -> m.group(0);
                };
            } catch (RuntimeException bad) {
                rep = m.group(0);
            }
            m.appendReplacement(out, Matcher.quoteReplacement(rep));
        }
        m.appendTail(out);
        return out.toString();
    }

    /** Registrable-looking host without {@code www.}; empty when the URL has none. */
    public static String host(String url) {
        if (url == null || url.isEmpty()) return "";
        try {
            String h = new URI(url.trim()).getHost();
            if (h == null) return "";
            h = h.toLowerCase(Locale.ROOT);
            return h.startsWith("www.") ? h.substring(4) : h;
        } catch (Exception e) {
            return "";
        }
    }

    /** "just now", "12 min ago", "3 hr ago", "2 days ago". */
    public static String ago(long nowMillis, long thenMillis) {
        long s = Math.max(0, (nowMillis - thenMillis) / 1000);
        if (s < 60) return "just now";
        long m = s / 60;
        if (m < 60) return m + " min ago";
        long h = m / 60;
        if (h < 24) return h + " hr ago";
        long d = h / 24;
        return d == 1 ? "1 day ago" : d + " days ago";
    }

    /** "4h 32m", "32m", "1h": reads cleanly in upper-case label fonts too. */
    public static String duration(long millis) {
        long m = Math.max(0, Math.round(millis / 60_000.0));
        long h = m / 60;
        m %= 60;
        if (h == 0) return m + "m";
        if (m == 0) return h + "h";
        return h + "h " + m + "m";
    }

    public static String integer(long value, Locale locale) {
        return NumberFormat.getIntegerInstance(locale).format(value);
    }

    /** Capitalises the first letter ("south of the Fiji Islands" → "South of …"). */
    static String sentence(String s) {
        if (s == null || s.isEmpty()) return "";
        return Character.toUpperCase(s.charAt(0)) + s.substring(1);
    }

    /** "© Jane Doe" stays; a bare name becomes "Image: Jane Doe". */
    public static String creditLine(String raw) {
        String c = clean(raw);
        if (c.isEmpty()) return "";
        String lower = c.toLowerCase(Locale.ROOT);
        if (c.startsWith("©") || lower.startsWith("(c)") || lower.startsWith("image") || lower.startsWith("photo")
                || lower.startsWith("credit") || lower.startsWith("copyright")) {
            return c.startsWith("(c)") || c.startsWith("(C)") ? "©" + c.substring(3) : c;
        }
        return "Image: " + c;
    }

    // ---- on this day ----------------------------------------------------------------------------

    public static final class Event {
        public final int year;
        public final String text;

        public Event(int year, String text) {
            this.year = year;
            this.text = text;
        }
    }

    private static final Pattern PICTURED = Pattern.compile(
            "\\s*\\((?:[^()]*?[\\s,])?(?:pictured|depicted|shown|illustrated)(?:[\\s,][^()]*)?\\)",
            Pattern.CASE_INSENSITIVE);

    /** Removes "(pictured)" style references to images we do not show. */
    public static String unpicture(String text) {
        String t = PICTURED.matcher(text).replaceAll("");
        return SPACE.matcher(t).replaceAll(" ").replace(" ,", ",").replace(" .", ".").trim();
    }

    public static String onThisDayUrl(int month, int day) {
        return String.format(Locale.ROOT,
                "https://api.wikimedia.org/feed/v1/wikipedia/en/onthisday/selected/%02d/%02d", month, day);
    }

    public static List<Event> parseOnThisDay(String body) {
        List<Event> out = new ArrayList<>();
        if (body == null) return out;
        try {
            JsonObject root = JsonParser.parseString(body).getAsJsonObject();
            JsonElement sel = root.has("selected") ? root.get("selected") : root.get("events");
            if (sel == null || !sel.isJsonArray()) return out;
            for (JsonElement e : sel.getAsJsonArray()) {
                if (!e.isJsonObject()) continue;
                JsonObject o = e.getAsJsonObject();
                String text = unpicture(clean(str(o, "text")));
                JsonElement y = o.get("year");
                if (text.isEmpty() || y == null || !y.isJsonPrimitive()) continue;
                try {
                    out.add(new Event(y.getAsInt(), text));
                } catch (RuntimeException ignored) {
                    // Non-numeric year.
                }
            }
        } catch (RuntimeException e) {
            out.clear();
        }
        return out;
    }

    /**
     * Picks {@code count} events: prefers 60–170 characters (never over 200 unless nothing else
     * remains), spreads them across eras, and returns them oldest first. Deterministic.
     */
    public static List<Event> pickEvents(List<Event> all, int count) {
        if (all.isEmpty() || count <= 0) return Collections.emptyList();
        List<Event> pool = new ArrayList<>();
        for (Event e : all) if (e.text.length() <= 200) pool.add(e);
        if (pool.size() < Math.min(count, all.size())) {
            for (Event e : all) if (!pool.contains(e)) pool.add(e);
        }
        pool.sort(Comparator.comparingDouble(Feeds::eventScore));
        List<Event> picked = new ArrayList<>();
        // Two passes: first insist on a decade between picks, then fill up with the rest.
        for (int pass = 0; pass < 2 && picked.size() < count; pass++) {
            for (Event e : pool) {
                if (picked.size() >= count) break;
                if (picked.contains(e)) continue;
                boolean near = false;
                if (pass == 0) for (Event p : picked) if (Math.abs(p.year - e.year) < 10) near = true;
                if (!near) picked.add(e);
            }
        }
        picked.sort(Comparator.comparingInt(e -> e.year));
        return picked;
    }

    /** Lower is better: distance from an ideal length, with a nudge towards older history. */
    static double eventScore(Event e) {
        int len = e.text.length();
        double lengthCost = len < 60 ? (60 - len) * 1.5 : len > 170 ? (len - 170) * 2.0 : Math.abs(len - 115) * 0.2;
        double eraBonus = e.year < 1900 ? -8 : e.year < 1990 ? -4 : 0;
        return lengthCost + eraBonus;
    }

    // ---- headlines ------------------------------------------------------------------------------

    public static final class Story {
        public final String title;
        public final String url;
        /** Source shown in the meta line: domain or feed name. */
        public final String source;
        /** Hacker News points/comments; -1 when unknown. */
        public final int points, comments;
        /** Epoch millis, 0 when unknown. */
        public final long time;

        public Story(String title, String url, String source, int points, int comments, long time) {
            this.title = title;
            this.url = url;
            this.source = source;
            this.points = points;
            this.comments = comments;
            this.time = time;
        }

        /** "312 points · example.com", "example.com · 2 h ago". */
        public String meta(long now, Locale locale) {
            List<String> parts = new ArrayList<>();
            if (points >= 0) parts.add(integer(points, locale) + (points == 1 ? " point" : " points"));
            if (!source.isEmpty()) parts.add(source);
            if (points < 0 && time > 0) parts.add(ago(now, time));
            return String.join(" · ", parts);
        }
    }


    /** A Hacker News story list: {@code top}, {@code best}, {@code new}, {@code ask} or {@code show}. */
    public static String hnListUrl(String list) {
        String name = switch (list == null ? "" : list) {
            case "best" -> "beststories";
            case "new" -> "newstories";
            case "ask" -> "askstories";
            case "show" -> "showstories";
            default -> "topstories";
        };
        return "https://hacker-news.firebaseio.com/v0/" + name + ".json";
    }

    public static String hnItemUrl(long id) {
        return "https://hacker-news.firebaseio.com/v0/item/" + id + ".json";
    }

    public static List<Long> parseIds(String body, int limit) {
        List<Long> out = new ArrayList<>();
        if (body == null) return out;
        try {
            for (JsonElement e : JsonParser.parseString(body).getAsJsonArray()) {
                if (out.size() >= limit) break;
                out.add(e.getAsLong());
            }
        } catch (RuntimeException e) {
            out.clear();
        }
        return out;
    }

    /** Null for dead/deleted items, jobs without titles, or malformed bodies. */
    public static Story parseHnItem(String body) {
        if (body == null) return null;
        try {
            JsonObject o = JsonParser.parseString(body).getAsJsonObject();
            if (o.has("dead") || o.has("deleted")) return null;
            String title = clean(str(o, "title"));
            if (title.isEmpty()) return null;
            String url = str(o, "url");
            String source = host(url);
            if (source.isEmpty()) {
                if (title.startsWith("Ask HN")) source = "Ask HN";
                else if (title.startsWith("Show HN")) source = "Show HN";
                else source = "Hacker News";
            }
            int points = o.has("score") ? o.get("score").getAsInt() : -1;
            int comments = o.has("descendants") ? o.get("descendants").getAsInt() : -1;
            long time = o.has("time") ? o.get("time").getAsLong() * 1000 : 0;
            return new Story(title, url, source, points, comments, time);
        } catch (RuntimeException e) {
            return null;
        }
    }

    private static final Pattern ITEM = Pattern.compile("<(item|entry)\\b[^>]*>(.*?)</\\1\\s*>",
            Pattern.DOTALL | Pattern.CASE_INSENSITIVE);
    private static final Pattern CHANNEL_TITLE = Pattern.compile("<title\\b[^>]*>(.*?)</title\\s*>",
            Pattern.DOTALL | Pattern.CASE_INSENSITIVE);
    private static final Pattern CDATA = Pattern.compile("<!\\[CDATA\\[(.*?)]]>", Pattern.DOTALL);
    private static final Pattern ATOM_LINK = Pattern.compile("<link\\b([^>]*)/?>", Pattern.CASE_INSENSITIVE);
    private static final Pattern HREF = Pattern.compile("href\\s*=\\s*[\"']([^\"']+)[\"']", Pattern.CASE_INSENSITIVE);
    private static final Pattern REL = Pattern.compile("rel\\s*=\\s*[\"']([^\"']+)[\"']", Pattern.CASE_INSENSITIVE);

    /** Tolerant RSS 2.0 / Atom parser (feeds in the wild are rarely valid XML). */
    public static List<Story> parseFeed(String body, int limit) {
        List<Story> out = new ArrayList<>();
        if (body == null) return out;
        int firstItem = indexOfItem(body);
        String head = firstItem < 0 ? body : body.substring(0, firstItem);
        Matcher ct = CHANNEL_TITLE.matcher(head);
        String feedName = ct.find() ? text(ct.group(1)) : "";
        Matcher m = ITEM.matcher(body);
        while (m.find() && out.size() < limit) {
            String item = m.group(2);
            String title = text(element(item, "title"));
            if (title.isEmpty()) continue;
            String link = text(element(item, "link"));
            if (link.isEmpty() || !link.startsWith("http")) link = atomLink(item);
            String date = text(firstNonEmpty(element(item, "pubDate"), element(item, "published"),
                    element(item, "updated"), element(item, "dc:date")));
            // Aggregators (Google News) name the publisher in <source> and repeat it as a
            // " - Publisher" suffix on the title; show it once, as the source.
            String publisher = text(element(item, "source"));
            String source;
            if (!publisher.isEmpty()) {
                source = publisher;
                if (title.endsWith(" - " + publisher)) title = title.substring(0, title.length() - publisher.length() - 3).trim();
            } else {
                source = host(link);
                if (source.isEmpty() || source.equals(host(feedHome(head)))) source = feedName.isEmpty() ? source : feedName;
            }
            out.add(new Story(title, link, source, -1, -1, parseDate(date)));
        }
        return out;
    }

    private static int indexOfItem(String body) {
        Matcher m = Pattern.compile("<(item|entry)\\b", Pattern.CASE_INSENSITIVE).matcher(body);
        return m.find() ? m.start() : -1;
    }

    private static String feedHome(String head) {
        String l = element(head, "link");
        return l.startsWith("http") ? text(l) : "";
    }

    private static String element(String xml, String name) {
        Matcher m = Pattern.compile("<" + Pattern.quote(name) + "\\b[^>]*?(?:/>|>(.*?)</" + Pattern.quote(name) + "\\s*>)",
                Pattern.DOTALL | Pattern.CASE_INSENSITIVE).matcher(xml);
        return m.find() && m.group(1) != null ? m.group(1) : "";
    }

    private static String atomLink(String item) {
        Matcher m = ATOM_LINK.matcher(item);
        String fallback = "";
        while (m.find()) {
            Matcher h = HREF.matcher(m.group(1));
            if (!h.find()) continue;
            Matcher r = REL.matcher(m.group(1));
            String rel = r.find() ? r.group(1) : "alternate";
            if ("alternate".equalsIgnoreCase(rel)) return decodeEntities(h.group(1));
            if (fallback.isEmpty()) fallback = decodeEntities(h.group(1));
        }
        return fallback;
    }

    private static String text(String raw) {
        if (raw == null) return "";
        Matcher c = CDATA.matcher(raw);
        StringBuilder sb = new StringBuilder();
        int last = 0;
        while (c.find()) {
            sb.append(raw, last, c.start()).append(c.group(1));
            last = c.end();
        }
        sb.append(raw.substring(last));
        // Entity-escaped markup (&lt;b&gt;) is decoded first, then stripped.
        return clean(decodeEntities(sb.toString()));
    }

    private static String firstNonEmpty(String... values) {
        for (String v : values) if (v != null && !v.isEmpty()) return v;
        return "";
    }

    static long parseDate(String s) {
        if (s == null || s.isEmpty()) return 0;
        try {
            return ZonedDateTime.parse(s, DateTimeFormatter.RFC_1123_DATE_TIME).toInstant().toEpochMilli();
        } catch (RuntimeException ignored) {
            // Not RFC 822.
        }
        try {
            return OffsetDateTime.parse(s).toInstant().toEpochMilli();
        } catch (RuntimeException ignored) {
            return 0;
        }
    }

    // ---- earthquakes ----------------------------------------------------------------------------

    public static final class Quake {
        public final double magnitude;
        public final String place;
        public final long time;

        public Quake(double magnitude, String place, long time) {
            this.magnitude = magnitude;
            this.place = place;
            this.time = time;
        }

        /** "M 4.6". */
        public String magnitudeLabel(Locale locale) {
            NumberFormat f = NumberFormat.getNumberInstance(locale);
            f.setMinimumFractionDigits(1);
            f.setMaximumFractionDigits(1);
            return "M " + f.format(magnitude);
        }

        /** "M 4.6 · 80 km SSW of Tual, Indonesia · 12 min ago". */
        public String line(long now, Locale locale) {
            return magnitudeLabel(locale) + " · " + place + " · " + ago(now, time);
        }
    }

    /** The smallest USGS summary feed that still contains {@code minMagnitude}. */
    public static String quakesUrl(double minMagnitude) {
        String feed = minMagnitude >= 4.5 ? "4.5_day" : minMagnitude >= 2.5 ? "2.5_day"
                : minMagnitude >= 1.0 ? "1.0_day" : "all_day";
        return "https://earthquake.usgs.gov/earthquakes/feed/v1.0/summary/" + feed + ".geojson";
    }

    /** Earthquakes (not blasts) at or above {@code minMagnitude}, newest first. */
    public static List<Quake> parseQuakes(String body, double minMagnitude, int count) {
        List<Quake> out = new ArrayList<>();
        if (body == null) return out;
        try {
            JsonArray features = JsonParser.parseString(body).getAsJsonObject().getAsJsonArray("features");
            for (JsonElement f : features) {
                JsonObject p = f.getAsJsonObject().getAsJsonObject("properties");
                if (p == null) continue;
                JsonElement mag = p.get("mag");
                if (mag == null || !mag.isJsonPrimitive()) continue;
                String type = str(p, "type");
                if (!type.isEmpty() && !"earthquake".equals(type)) continue;
                double m = mag.getAsDouble();
                if (m + 1e-9 < minMagnitude) continue;
                String place = sentence(clean(str(p, "place")));
                if (place.isEmpty()) place = "Unknown location";
                long time = p.has("time") && p.get("time").isJsonPrimitive() ? p.get("time").getAsLong() : 0;
                out.add(new Quake(m, place, time));
            }
        } catch (RuntimeException e) {
            out.clear();
            return out;
        }
        out.sort((a, b) -> Long.compare(b.time, a.time));
        return out.size() > count ? new ArrayList<>(out.subList(0, count)) : out;
    }

    // ---- ISS ------------------------------------------------------------------------------------

    public static final String ISS_NOW = "https://api.wheretheiss.at/v1/satellites/25544";

    public static String issPositionsUrl(long[] epochSeconds) {
        StringBuilder sb = new StringBuilder("https://api.wheretheiss.at/v1/satellites/25544/positions?timestamps=");
        for (int i = 0; i < epochSeconds.length; i++) {
            if (i > 0) sb.append(',');
            sb.append(epochSeconds[i]);
        }
        return sb.append("&units=kilometers").toString();
    }

    public static final class IssFix {
        /** Epoch seconds. */
        public final long time;
        public final double latitude, longitude, altitudeKm, velocityKmh;
        /** {@code daylight}, {@code eclipsed} or empty. */
        public final String visibility;

        public IssFix(long time, double latitude, double longitude, double altitudeKm, double velocityKmh, String visibility) {
            this.time = time;
            this.latitude = latitude;
            this.longitude = longitude;
            this.altitudeKm = altitudeKm;
            this.velocityKmh = velocityKmh;
            this.visibility = visibility;
        }
    }

    /** Accepts one fix object or an array of them (the positions endpoint). */
    public static List<IssFix> parseIss(String body) {
        List<IssFix> out = new ArrayList<>();
        if (body == null) return out;
        try {
            JsonElement root = JsonParser.parseString(body);
            if (root.isJsonArray()) {
                for (JsonElement e : root.getAsJsonArray()) addFix(out, e);
            } else {
                addFix(out, root);
            }
        } catch (RuntimeException e) {
            out.clear();
        }
        out.sort(Comparator.comparingLong(f -> f.time));
        return out;
    }

    private static void addFix(List<IssFix> out, JsonElement e) {
        if (!e.isJsonObject()) return;
        JsonObject o = e.getAsJsonObject();
        if (!o.has("latitude") || !o.has("longitude") || !o.has("timestamp")) return;
        double lat = o.get("latitude").getAsDouble(), lon = o.get("longitude").getAsDouble();
        if (Math.abs(lat) > 90 || Math.abs(lon) > 180) return;
        out.add(new IssFix(o.get("timestamp").getAsLong(), lat, lon,
                o.has("altitude") ? o.get("altitude").getAsDouble() : Double.NaN,
                o.has("velocity") ? o.get("velocity").getAsDouble() : Double.NaN,
                str(o, "visibility")));
    }

    /** "32.90° N", "111.00° W". */
    public static String latitude(double lat, int decimals, Locale locale) {
        return coordinate(Math.abs(lat), decimals, locale) + (lat >= 0 ? " N" : " S");
    }

    public static String longitude(double lon, int decimals, Locale locale) {
        return coordinate(Math.abs(lon), decimals, locale) + (lon >= 0 ? " E" : " W");
    }

    private static String coordinate(double v, int decimals, Locale locale) {
        NumberFormat f = NumberFormat.getNumberInstance(locale);
        f.setMinimumFractionDigits(decimals);
        f.setMaximumFractionDigits(decimals);
        f.setGroupingUsed(false);
        return f.format(v) + "°";
    }

    // ---- json helpers ---------------------------------------------------------------------------

    static String str(JsonObject o, String key) {
        JsonElement v = o.get(key);
        return v != null && v.isJsonPrimitive() ? v.getAsString() : "";
    }
}
