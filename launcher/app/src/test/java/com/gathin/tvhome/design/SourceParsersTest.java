package com.gathin.tvhome.design;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import org.junit.Test;

import java.util.List;

public class SourceParsersTest {
    private static final String FEATURED = "{\"tfa\":{},\"image\":{"
            + "\"title\":\"File:Lake_Bled_at_dawn.jpg\","
            + "\"thumbnail\":{\"source\":\"https://upload.wikimedia.org/wikipedia/commons/thumb/a/ab/Lake_Bled_at_dawn.jpg/640px-Lake_Bled_at_dawn.jpg\",\"width\":640,\"height\":427},"
            + "\"image\":{\"source\":\"https://upload.wikimedia.org/wikipedia/commons/a/ab/Lake_Bled_at_dawn.jpg\",\"width\":6000,\"height\":4000},"
            + "\"description\":{\"text\":\"Lake Bled\\n at dawn, Slovenia\",\"lang\":\"en\"},"
            + "\"artist\":{\"text\":\"Jane Doe\"},"
            + "\"license\":{\"type\":\"CC BY-SA 4.0\"}}}";

    @Test
    public void wikimediaPictureOfTheDayUsesAScreenSizedThumbnailForLargeOriginals() {
        SourceParsers.Item item = SourceParsers.wikimedia(FEATURED);
        assertEquals("https://upload.wikimedia.org/wikipedia/commons/thumb/a/ab/Lake_Bled_at_dawn.jpg/1920px-Lake_Bled_at_dawn.jpg", item.url);
        assertEquals("Lake Bled at dawn, Slovenia", item.title);
        assertEquals("Jane Doe · CC BY-SA 4.0", item.credit);
    }

    @Test
    public void smallRasterOriginalsAreUsedAsIsAndTitleFallsBackToTheFileName() {
        String json = "{\"image\":{\"title\":\"File:Small_owl.png\","
                + "\"image\":{\"source\":\"https://upload.wikimedia.org/wikipedia/commons/1/12/Small_owl.png\",\"width\":1200}}}";
        SourceParsers.Item item = SourceParsers.wikimedia(json);
        assertEquals("https://upload.wikimedia.org/wikipedia/commons/1/12/Small_owl.png", item.url);
        assertEquals("Small owl", item.title);
        assertEquals("", item.credit);
    }

    @Test
    public void daysWithoutAnImageOrWithInsecureUrlsAreSkipped() {
        assertNull(SourceParsers.wikimedia("{\"tfa\":{}}"));
        assertNull(SourceParsers.wikimedia("not json"));
        assertNull(SourceParsers.wikimedia("{\"image\":{\"image\":{\"source\":\"http://example.com/a.jpg\",\"width\":10}}}"));
    }

    @Test
    public void jsonFeedsAcceptStringsAndObjects() {
        List<SourceParsers.Item> items = SourceParsers.jsonFeed(
                "{\"images\":[\"https://a.example/1.jpg\",{\"image\":\"https://a.example/2.jpg\",\"title\":\"Two\"},\"http://insecure/3.jpg\"]}");
        assertEquals(2, items.size());
        assertEquals("Two", items.get(1).title);
        assertEquals(1, SourceParsers.jsonFeed("[{\"url\":\"https://a.example/x.webp\"}]").size());
    }
}
