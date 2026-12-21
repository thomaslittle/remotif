package com.gathin.tvhome.panel;

import java.text.Normalizer;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;

/**
 * Ranks panel entries for a typed query: accents and case are ignored; a match at the start of the
 * label or of any word ranks first, then anywhere in the label, then letters in order
 * ("ntfx" finds Netflix). Ties keep their original order. Plain Java.
 */
final class PanelSearch {
    static final int MAX_RESULTS = 12;

    private PanelSearch() {}

    static String normalize(String s) {
        String n = Normalizer.normalize(s == null ? "" : s, Normalizer.Form.NFD);
        return n.replaceAll("\\p{M}+", "").toLowerCase(Locale.ROOT).trim();
    }

    /** 0 = word prefix, 1 = substring, 2 = subsequence, -1 = no match. */
    static int score(String label, String query) {
        String l = normalize(label), q = normalize(query);
        if (q.isEmpty()) return 0;
        if (l.startsWith(q)) return 0;
        for (String word : l.split("[^\\p{L}\\p{N}]+")) if (word.startsWith(q)) return 0;
        if (l.contains(q)) return 1;
        int i = 0;
        for (int k = 0; k < l.length() && i < q.length(); k++) if (l.charAt(k) == q.charAt(i)) i++;
        return i == q.length() ? 2 : -1;
    }

    static <T extends Labeled> List<T> rank(List<T> items, String query) {
        List<T> out = new ArrayList<>();
        for (int tier = 0; tier <= 2; tier++) {
            for (T item : items) {
                if (score(item.label(), query) == tier) out.add(item);
                if (out.size() == MAX_RESULTS) return out;
            }
            if (normalize(query).isEmpty()) break;
        }
        return Collections.unmodifiableList(out);
    }

    interface Labeled {
        String label();
    }
}
