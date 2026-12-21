package com.gathin.tvhome.design;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import com.google.gson.JsonParser;

import org.junit.Test;

import java.util.Arrays;
import java.util.List;

public class MotionSpecTest {
    @Test
    public void entrancesStaggerByRowThenColumnThenDocumentOrder() {
        List<int[]> rects = Arrays.asList(
                new int[]{900, 300},   // 0
                new int[]{96, 58},     // 1
                new int[]{680, 58},    // 2
                new int[]{96, 300},    // 3
                new int[]{96, 58});    // 4: same spot as 1, later in the document
        assertEquals(Arrays.asList(1, 4, 2, 3, 0), MotionSpec.readingOrder(rects));
    }

    @Test
    public void surfaceMotionOverridesThemeFieldByField() {
        MotionSpec spec = MotionSpec.resolve(
                JsonParser.parseString("{\"entrance\":{\"type\":\"wipe\",\"durationMs\":820,\"staggerMs\":55},"
                        + "\"focus\":{\"type\":\"underline\",\"color\":\"accent\"},"
                        + "\"ambient\":{\"type\":\"kenburns\",\"overlay\":\"starfield\",\"overlayIntensity\":0.35}}"),
                JsonParser.parseString("{\"entrance\":{\"type\":\"fade\",\"durationMs\":1400},"
                        + "\"ambient\":{\"type\":\"none\"}}"));
        assertEquals("fade", spec.entrance.type);
        assertEquals(1400, spec.entrance.durationMs);
        assertEquals(55, spec.entrance.staggerMs);
        assertEquals("underline", spec.focus.type);
        assertEquals("accent", spec.focus.color);
        assertEquals("none", spec.ambient.type);
        assertEquals("starfield", spec.ambient.overlay);
        assertEquals(0.35f, spec.ambient.overlayIntensity, 1e-6);
    }

    @Test
    public void defaultsWhenNothingIsSet() {
        MotionSpec spec = MotionSpec.resolve(null, null);
        assertEquals("fade", spec.entrance.type);
        assertEquals("lift", spec.focus.type);
        assertEquals(1.08f, spec.focus.scale, 1e-6);
        assertNull(spec.focus.color);
        assertEquals("none", spec.ambient.type);
        assertEquals("none", spec.ambient.overlay);
    }

    @Test
    public void widgetMotionReadsStringOrObjectEntrances() {
        MotionSpec.WidgetMotion a = MotionSpec.widget(
                JsonParser.parseString("{\"entrance\":\"flap\",\"delayMs\":300,\"loop\":\"spin\"}"));
        assertEquals("flap", a.entrance);
        assertEquals(300, a.delayMs);
        assertEquals("spin", a.loop);
        assertNull(a.durationMs);
        MotionSpec.WidgetMotion b = MotionSpec.widget(
                JsonParser.parseString("{\"entrance\":{\"type\":\"Drop\",\"durationMs\":500}}"));
        assertEquals("drop", b.entrance);
        assertEquals(Long.valueOf(500), b.durationMs);
        assertEquals("none", b.loop);
        assertEquals("none", MotionSpec.widget(null).loop);
    }
}
