package com.gathin.tvhome.design.widgets;

import java.time.LocalDate;
import java.time.format.DateTimeFormatter;
import java.time.format.FormatStyle;
import java.time.format.TextStyle;
import java.time.temporal.WeekFields;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** {@code text} widget placeholders and the greeting's time-of-day rule (pure Java). */
public final class Placeholders {
    private static final Pattern TOKEN =
            Pattern.compile("\\{(weekday|date|place|dayOfYear|year|week)\\}");
    /** Separators that split a line into removable segments: " · ", " • ", " | ", " / ", dashes. */
    private static final Pattern SEPARATOR =
            Pattern.compile("\\s+[\\u00B7\\u2022|/\\u2013\\u2014]\\s+");

    private Placeholders() {}

    public static boolean has(String text) {
        return text != null && TOKEN.matcher(text).find();
    }

    /**
     * Replaces placeholders. When {@code place} is unknown, the separator-delimited segment that
     * holds {@code {place}} is dropped ("Vol. 1 · {place} edition" → "Vol. 1"); without
     * separators only the token is removed.
     */
    public static String apply(String text, LocalDate date, String place, Locale locale) {
        if (text == null || text.isEmpty()) return "";
        String source = text;
        boolean noPlace = place == null || place.trim().isEmpty();
        if (noPlace && source.contains("{place}")) source = dropPlace(source);
        Matcher m = TOKEN.matcher(source);
        // StringBuffer: the StringBuilder overloads need API 34.
        StringBuffer out = new StringBuffer();
        while (m.find()) {
            m.appendReplacement(out, Matcher.quoteReplacement(value(m.group(1), date, place, locale)));
        }
        m.appendTail(out);
        return out.toString();
    }

    private static String value(String token, LocalDate date, String place, Locale locale) {
        return switch (token) {
            case "weekday" -> date.getDayOfWeek().getDisplayName(TextStyle.FULL, locale);
            case "date" -> DateTimeFormatter.ofLocalizedDate(FormatStyle.LONG).withLocale(locale).format(date);
            case "place" -> place == null ? "" : place.trim();
            case "dayOfYear" -> String.valueOf(date.getDayOfYear());
            case "year" -> String.valueOf(date.getYear());
            case "week" -> String.valueOf(date.get(WeekFields.ISO.weekOfWeekBasedYear()));
            default -> "";
        };
    }

    private static String dropPlace(String text) {
        Matcher sep = SEPARATOR.matcher(text);
        List<String> segments = new ArrayList<>();
        List<String> separators = new ArrayList<>();
        int at = 0;
        while (sep.find()) {
            segments.add(text.substring(at, sep.start()));
            separators.add(sep.group());
            at = sep.end();
        }
        segments.add(text.substring(at));
        if (segments.size() == 1) {
            return text.replace("{place}", "").replaceAll("\\s{2,}", " ").trim();
        }
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < segments.size(); i++) {
            String segment = segments.get(i);
            if (segment.contains("{place}")) continue;
            if (out.length() > 0) out.append(separators.get(Math.max(0, i - 1)));
            out.append(segment);
        }
        return out.toString().trim();
    }

    /** {@code morning} 05–12, {@code afternoon} 12–17, {@code evening} 17–22, else {@code night}. */
    public static String dayPart(int hour) {
        if (hour >= 5 && hour < 12) return "morning";
        if (hour >= 12 && hour < 17) return "afternoon";
        if (hour >= 17 && hour < 22) return "evening";
        return "night";
    }
}
