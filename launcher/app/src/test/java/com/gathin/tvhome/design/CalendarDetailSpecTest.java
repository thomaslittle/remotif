package com.gathin.tvhome.design;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import com.gathin.tvhome.core.doc.ThemeDocument;
import com.gathin.tvhome.core.doc.WidgetNode;

import org.junit.Test;

import java.util.List;

public class CalendarDetailSpecTest {
    private static final String TODAY_CANVAS = "{\"schemaVersion\":1,\"surfaces\":{\"home\":{\"widgets\":["
            + "{\"id\":\"today\",\"type\":\"canvas\",\"rect\":{\"x\":40,\"y\":128,\"w\":530,\"h\":690},"
            + "\"detail\":{\"kind\":\"calendar\",\"open\":true,\"title\":\"Today\","
            + "\"sections\":[\"month\",\"agenda\",\"upcoming\"]}}]}}}";

    @Test
    public void anExistingCanvasCanOptIntoTheNativeCalendarWindow() {
        ThemeDocument doc = DesignStore.parse(TODAY_CANVAS);
        WidgetNode node = doc.widgets("home").get(0);
        DetailSpec spec = DetailSpec.of(doc);
        assertTrue(spec.opens(node));
        assertEquals("calendar", DetailSpec.kind(node));
        assertEquals("Today", DetailSpec.title(node));
        assertEquals(List.of("month", "agenda", "upcoming"), DetailSpec.sections(node));
    }

    @Test
    public void aCanvasWithoutTheOptInStaysGenericAndIsNotACard() {
        ThemeDocument doc = DesignStore.parse("{\"schemaVersion\":1,\"surfaces\":{\"home\":{\"widgets\":["
                + "{\"id\":\"today\",\"type\":\"canvas\",\"rect\":{\"x\":0,\"y\":0,\"w\":100,\"h\":100}}]}}}");
        WidgetNode node = doc.widgets("home").get(0);
        assertFalse(DetailSpec.of(doc).opens(node));
        assertEquals("generic", DetailSpec.kind(node));
    }

    @Test
    public void anExplicitlyUnfocusableCanvasStillBecomesACardWhenItOptsIn() {
        ThemeDocument doc = DesignStore.parse("{\"schemaVersion\":1,\"surfaces\":{\"home\":{\"widgets\":["
                + "{\"id\":\"today\",\"type\":\"canvas\",\"rect\":{\"x\":40,\"y\":128,\"w\":530,\"h\":690},"
                + "\"focusable\":false,\"focusScope\":false,\"z\":6,"
                + "\"detail\":{\"kind\":\"calendar\",\"open\":true}}]}}}");
        WidgetNode node = doc.widgets("home").get(0);
        // DesignHost.focusable() tests e.card before the node flag, and placeWidget()
        // calls setFocusable(true) for every card, so the explicit false cannot veto it.
        assertTrue(DetailSpec.of(doc).opens(node));
        assertEquals("calendar", DetailSpec.kind(node));
    }

    @Test
    public void theCalendarWidgetKeepsItsOwnDefaultOptIn() {
        ThemeDocument doc = DesignStore.parse("{\"schemaVersion\":1,\"surfaces\":{\"home\":{\"widgets\":["
                + "{\"id\":\"month\",\"type\":\"calendar\",\"rect\":{\"x\":0,\"y\":0,\"w\":300,\"h\":300}}]}}}");
        WidgetNode node = doc.widgets("home").get(0);
        assertTrue(DetailSpec.of(doc).opens(node));
        assertEquals("calendar", DetailSpec.kind(node));
    }
}
