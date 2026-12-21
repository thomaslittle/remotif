package com.gathin.tvhome.design;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import com.gathin.tvhome.core.doc.ThemeDocument;
import com.gathin.tvhome.core.doc.WidgetNode;

import org.junit.Test;

/**
 * The Today canvas paints two cards (Today above Conditions) and a reflection, but only Today is
 * interactive. {@code card.focus} narrows the card shape to that upper polygon, in canvas units
 * relative to the widget's rect; widgets without it keep their rect (or their {@code card.outline}).
 */
public class CardFocusShapeTest {
    private static final String UPPER = "[[9.928,48],[393.928,48],[453.448,296],[69.448,296]]";

    private static WidgetNode single(String today) {
        return DesignStore.parse("{\"schemaVersion\":1,\"surfaces\":{\"home\":{\"widgets\":[" + today + "]}}}")
                .widgets("home").get(0);
    }

    @Test
    public void theTodayFocusPolygonSelectsOnlyTheUpperCard() {
        ThemeDocument doc = DesignStore.parse("{\"schemaVersion\":1,\"surfaces\":{\"home\":{\"widgets\":["
                + "{\"id\":\"today\",\"type\":\"canvas\","
                + "\"rect\":{\"x\":40,\"y\":128,\"w\":530,\"h\":690},"
                + "\"detail\":{\"kind\":\"calendar\",\"open\":true,\"title\":\"Today\"},"
                + "\"card\":{\"focus\":" + UPPER + "}}]}}}");
        WidgetNode node = doc.widgets("home").get(0);
        assertTrue(DetailSpec.of(doc).opens(node));

        float[] focus = DetailSpec.outline(node);
        assertNotNull(focus);
        assertArrayEquals(new float[]{9.928f, 48, 393.928f, 48, 453.448f, 296, 69.448f, 296}, focus, 1e-4f);
        // A focus region is part of this widget's own drawing: it grows with the paint on focus.
        assertFalse(DetailSpec.cardShape(node).paintedElsewhere());

        // The ring's bounds are the authored Today parallelogram: well above Conditions (y 314).
        float minX = Float.MAX_VALUE, minY = Float.MAX_VALUE, maxX = -Float.MAX_VALUE, maxY = -Float.MAX_VALUE;
        for (int i = 0; i < focus.length; i += 2) {
            minX = Math.min(minX, focus[i]);
            maxX = Math.max(maxX, focus[i]);
            minY = Math.min(minY, focus[i + 1]);
            maxY = Math.max(maxY, focus[i + 1]);
        }
        assertEquals(9.928f, minX, 1e-4f);
        assertEquals(48f, minY, 1e-4f);
        assertEquals(453.448f, maxX, 1e-4f);
        assertEquals(296f, maxY, 1e-4f);
        assertTrue("Today stays above the Conditions panel", maxY < 314f);
        assertTrue("Today stays inside its widget", maxX < 530f && maxY < 690f);

        // Points inside the upper card, and inside the lower card/reflection, tell them apart.
        assertTrue(contains(focus, 230f, 170f));
        assertTrue(contains(focus, 40f, 60f));
        assertFalse(contains(focus, 295f, 438f)); // Conditions background (y 314..562)
        assertFalse(contains(focus, 310f, 600f)); // Conditions reflection (y 568..648)
    }

    @Test
    public void anAuthoredOutlineStillDefinesTheCardWithoutFocus() {
        WidgetNode node = single("{\"id\":\"wx\",\"type\":\"weather\","
                + "\"rect\":{\"x\":196,\"y\":500,\"w\":290,\"h\":176},"
                + "\"card\":{\"outline\":[[-82.232,-58],[301.768,-58],[361.288,190],[-22.712,190]]}}");
        assertArrayEquals(new float[]{-82.232f, -58, 301.768f, -58, 361.288f, 190, -22.712f, 190},
                DetailSpec.outline(node), 1e-4f);
        // An outline names a card painted elsewhere, so focus must not grow its ring off it.
        assertTrue(DetailSpec.cardShape(node).paintedElsewhere());
    }

    @Test
    public void focusWinsOverAWiderPaintedOutline() {
        WidgetNode node = single("{\"id\":\"today\",\"type\":\"canvas\","
                + "\"rect\":{\"x\":40,\"y\":128,\"w\":530,\"h\":690},"
                + "\"detail\":{\"kind\":\"calendar\",\"open\":true},"
                + "\"card\":{\"outline\":[[0,0],[530,0],[530,690],[0,690]],"
                + "\"focus\":" + UPPER + "}}");
        assertArrayEquals(new float[]{9.928f, 48, 393.928f, 48, 453.448f, 296, 69.448f, 296},
                DetailSpec.outline(node), 1e-4f);
    }

    @Test
    public void ordinaryWidgetsKeepTheRectBehaviour() {
        WidgetNode node = single("{\"id\":\"today\",\"type\":\"canvas\","
                + "\"rect\":{\"x\":40,\"y\":128,\"w\":530,\"h\":690},"
                + "\"detail\":{\"kind\":\"calendar\",\"open\":true}}");
        assertNull(DetailSpec.outline(node));
    }

    @Test
    public void aMalformedFocusFallsBackToTheOutlineThenTheRect() {
        WidgetNode withOutline = single("{\"id\":\"wx\",\"type\":\"weather\","
                + "\"rect\":{\"x\":0,\"y\":0,\"w\":100,\"h\":100},"
                + "\"card\":{\"outline\":[[0,0],[100,0],[100,100],[0,100]],\"focus\":[[0,0],[1,1]]}}");
        assertArrayEquals(new float[]{0, 0, 100, 0, 100, 100, 0, 100},
                DetailSpec.outline(withOutline), 1e-4f);

        WidgetNode withoutOutline = single("{\"id\":\"wx\",\"type\":\"weather\","
                + "\"rect\":{\"x\":0,\"y\":0,\"w\":100,\"h\":100},\"card\":{\"focus\":\"today\"}}");
        assertNull(DetailSpec.outline(withoutOutline));
    }

    /** Even-odd ray cast over an [x,y,...] polygon. */
    private static boolean contains(float[] polygon, float x, float y) {
        boolean inside = false;
        int n = polygon.length / 2;
        for (int i = 0, j = n - 1; i < n; j = i++) {
            float xi = polygon[i * 2], yi = polygon[i * 2 + 1];
            float xj = polygon[j * 2], yj = polygon[j * 2 + 1];
            if ((yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi) inside = !inside;
        }
        return inside;
    }
}
