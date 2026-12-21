package com.gathin.tvhome.design.widgets;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;

import org.junit.Test;

public class FeedsTest {

    @Test
    public void onThisDayParsesAndDropsPictured() {
        List<Feeds.Event> all = Feeds.parseOnThisDay(Fixtures.read("onthisday_10_20.json"));
        assertEquals(17, all.size());
        for (Feeds.Event e : all) assertFalse(e.text, e.text.contains("pictured"));
        Feeds.Event chad = all.get(1);
        assertEquals(2022, chad.year);
        assertTrue(chad.text.startsWith("Protests broke out across Chad after President Mahamat Déby declared"));
    }

    @Test
    public void pickSpreadsErasAndKeepsTextShort() {
        List<Feeds.Event> picked = Feeds.pickEvents(Feeds.parseOnThisDay(Fixtures.read("onthisday_10_20.json")), 6);
        assertEquals(6, picked.size());
        Set<Integer> decades = new HashSet<>();
        int prev = Integer.MIN_VALUE;
        for (Feeds.Event e : picked) {
            assertTrue(e.text.length() <= 200);
            assertTrue("chronological", e.year >= prev);
            prev = e.year;
            decades.add(e.year / 10);
        }
        assertEquals(6, decades.size());
        assertTrue(Feeds.pickEvents(List.of(), 3).isEmpty());
    }

    @Test
    public void unpictureVariants() {
        assertEquals("Maria Theresa ascended the throne.", Feeds.unpicture("Maria Theresa (pictured) ascended the throne."));
        assertEquals("A ship sank.", Feeds.unpicture("A ship (pictured in 1910) sank."));
        assertEquals("The bridge opened.", Feeds.unpicture("The bridge (depicted) opened."));
        assertEquals("Kept (1990) text", Feeds.unpicture("Kept (1990) text"));
    }

    @Test
    public void hackerNews() {
        List<Long> ids = Feeds.parseIds(Fixtures.read("hn_topstories.json"), 4);
        assertEquals(4, ids.size());
        assertEquals(50168396L, (long) ids.get(0));
        Feeds.Story s = Feeds.parseHnItem(Fixtures.read("hn_item.json"));
        assertEquals("Voxtral 3", s.title);
        assertEquals("mistral.ai", s.source);
        assertEquals(210, s.points);
        assertEquals("210 points · mistral.ai", s.meta(0, Locale.US));
        Feeds.Story ask = Feeds.parseHnItem("{\"title\":\"Ask HN: Tea?\",\"score\":1234,\"time\":1}");
        assertEquals("1,234 points · Ask HN", ask.meta(0, Locale.US));
        assertNull(Feeds.parseHnItem("{\"deleted\":true,\"id\":1}"));
        assertNull(Feeds.parseHnItem("null"));
    }

    @Test
    public void rssWithCdataAndFeedName() {
        List<Feeds.Story> items = Feeds.parseFeed(Fixtures.read("bbc_rss.xml"), 10);
        assertEquals(4, items.size());
        Feeds.Story first = items.get(0);
        assertTrue(first.title.startsWith("Two re-arrested on suspicion"));
        assertTrue(first.time > 0);
        assertFalse(first.source.isEmpty());
        List<Feeds.Story> hn = Feeds.parseFeed(Fixtures.read("hnrss.xml"), 2);
        assertEquals(2, hn.size());
        assertEquals("What Shall I Teach My Son?", hn.get(0).title);
        assertEquals("stevekrouse.com", hn.get(0).source);
        assertTrue(hn.get(0).meta(hn.get(0).time + 3 * 3_600_000L, Locale.US).endsWith("stevekrouse.com · 3 hr ago"));
    }

    @Test
    public void atomLinksAndDates() {
        List<Feeds.Story> items = Feeds.parseFeed(Fixtures.read("verge_atom.xml"), 10);
        assertEquals(3, items.size());
        assertEquals("The $20,000 Voxel bot will help you find misplaced things around your home", items.get(0).title);
        assertEquals("theverge.com", items.get(0).source);
        assertTrue(items.get(0).url.startsWith("https://www.theverge.com/tech/"));
        assertTrue(items.get(0).time > 0);
        assertTrue(Feeds.parseFeed("not xml at all", 5).isEmpty());
    }

    @Test
    public void quakesNewestFirstAndFiltered() {
        String body = Fixtures.read("usgs_2.5_day.json");
        List<Feeds.Quake> all = Feeds.parseQuakes(body, 2.5, 100);
        assertEquals(12, all.size());
        for (int i = 1; i < all.size(); i++) assertTrue(all.get(i - 1).time >= all.get(i).time);
        List<Feeds.Quake> big = Feeds.parseQuakes(body, 4.5, 3);
        assertEquals(3, big.size());
        for (Feeds.Quake q : big) assertTrue(q.magnitude >= 4.5);
        Feeds.Quake fiji = null;
        for (Feeds.Quake q : all) if (q.place.contains("Fiji")) fiji = q;
        assertEquals("South of the Fiji Islands", fiji.place);
        assertEquals("M 4.8 · South of the Fiji Islands · 12 min ago", fiji.line(fiji.time + 12 * 60_000L, Locale.US));
        assertEquals("M 4,8", fiji.magnitudeLabel(Locale.GERMANY));
        assertTrue(Feeds.quakesUrl(1.5).endsWith("1.0_day.geojson"));
        assertTrue(Feeds.quakesUrl(4.0).endsWith("2.5_day.geojson"));
        assertTrue(Feeds.quakesUrl(0).endsWith("all_day.geojson"));
    }

    @Test
    public void issFixes() {
        List<Feeds.IssFix> now = Feeds.parseIss(Fixtures.read("iss_now.json"));
        assertEquals(1, now.size());
        assertEquals(32.8987, now.get(0).latitude, 1e-3);
        assertEquals("daylight", now.get(0).visibility);
        List<Feeds.IssFix> trail = Feeds.parseIss(Fixtures.read("iss_positions.json"));
        assertEquals(7, trail.size());
        assertTrue(trail.get(0).time < trail.get(6).time);
        assertEquals("32.90° N", Feeds.latitude(32.8987, 2, Locale.US));
        assertEquals("111.0° W", Feeds.longitude(-111.0014, 1, Locale.US));
        assertTrue(Feeds.issPositionsUrl(new long[] {1, 2}).contains("timestamps=1,2&units=kilometers"));
    }

    @Test
    public void textHelpers() {
        assertEquals("Tom & Jerry — “ok”", Feeds.clean("<b>Tom</b> &amp; Jerry &mdash; &ldquo;ok&rdquo;"));
        assertEquals("é", Feeds.clean("&#233;"));
        assertEquals("example.com", Feeds.host("https://www.example.com/a?b"));
        assertEquals("", Feeds.host("not a url"));
        assertEquals("just now", Feeds.ago(10_000, 0));
        assertEquals("12 min ago", Feeds.ago(12 * 60_000L, 0));
        assertEquals("2 days ago", Feeds.ago(50 * 3_600_000L, 0));
        assertEquals("3 hr ago", Feeds.ago(3 * 3_600_000L, 0));
        assertEquals("4h 32m", Feeds.duration((4 * 60 + 32) * 60_000L));
        assertEquals("1h", Feeds.duration(3_600_000L));
        assertEquals("45m", Feeds.duration(45 * 60_000L));
    }
}
