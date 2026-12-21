package com.gathin.tvhome.design.widgets;

import java.time.LocalDate;
import java.time.ZoneId;
import java.time.ZonedDateTime;
import java.util.ArrayList;
import java.util.List;

/** {@code worldclock} zone entries ("Label=Area/City"), pure Java. */
public final class Zones {
    public static final class Zone {
        public final String label;
        public final ZoneId id;

        Zone(String label, ZoneId id) {
            this.label = label;
            this.id = id;
        }
    }

    private Zones() {}

    /** Valid entries in order; unknown zone ids are skipped. A bare id is labelled by its city. */
    public static List<Zone> parse(List<String> specs) {
        List<Zone> out = new ArrayList<>();
        if (specs == null) return out;
        for (String spec : specs) {
            if (spec == null || spec.isBlank()) continue;
            int eq = spec.indexOf('=');
            String label = eq >= 0 ? spec.substring(0, eq).trim() : "";
            String id = (eq >= 0 ? spec.substring(eq + 1) : spec).trim();
            try {
                ZoneId zone = ZoneId.of(id);
                if (label.isEmpty()) {
                    int slash = id.lastIndexOf('/');
                    label = (slash >= 0 ? id.substring(slash + 1) : id).replace('_', ' ');
                }
                out.add(new Zone(label, zone));
            } catch (RuntimeException ignored) {
                // Unknown or malformed zone id.
            }
        }
        return out;
    }

    /** Calendar-day difference of {@code zone} relative to {@code local}: -1, 0 or +1. */
    public static int dayOffset(ZonedDateTime local, ZoneId zone) {
        LocalDate there = local.withZoneSameInstant(zone).toLocalDate();
        return (int) Math.signum(there.toEpochDay() - local.toLocalDate().toEpochDay());
    }
}
