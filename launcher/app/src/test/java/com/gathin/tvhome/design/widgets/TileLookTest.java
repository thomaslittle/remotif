package com.gathin.tvhome.design.widgets;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotEquals;
import static org.junit.Assert.assertTrue;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;


import org.junit.Test;

/** The shared tile look: badge, footer rule and side-shade defaults, guards and cache identity. */
public class TileLookTest {
    private static JsonElement json(String text) {
        return JsonParser.parseString(text);
    }

    @Test
    public void badgeDefaultsOnWhenAbsentOrNotBoolean() {
        assertTrue(AppTileView.Look.showIndexBadge(null));
        assertTrue(AppTileView.Look.showIndexBadge(json("true")));
        assertTrue(AppTileView.Look.showIndexBadge(json("\"false\"")));
        assertTrue(AppTileView.Look.showIndexBadge(json("0")));
        assertTrue(AppTileView.Look.showIndexBadge(json("null")));
    }

    @Test
    public void falseParsesOff() {
        assertFalse(AppTileView.Look.showIndexBadge(json("false")));
    }

    @Test
    public void onlyShardCardsDrawTheBadge() {
        assertTrue(AppTileView.Look.drawsIndexBadge("shard", true));
        assertFalse(AppTileView.Look.drawsIndexBadge("shard", false));
        for (String kind : new String[] {"banner", "icon", "circle", "text", "index", "row", "swatch", "poster"}) {
            assertFalse(kind, AppTileView.Look.drawsIndexBadge(kind, true));
        }
    }

    @Test
    public void footerInsetDefaultsToAutoAndClampsExplicitPixels() {
        assertEquals(-1, AppTileView.Look.footerRuleInset(null));
        assertEquals(-1, AppTileView.Look.footerRuleInset(json("\"12\"")));
        assertEquals(-1, AppTileView.Look.footerRuleInset(json("null")));
        assertEquals(-1, AppTileView.Look.footerRuleInset(json("-4")));
        assertEquals(0, AppTileView.Look.footerRuleInset(json("0")));
        assertEquals(37, AppTileView.Look.footerRuleInset(json("37")));
        assertEquals(200, AppTileView.Look.footerRuleInset(json("999")));
    }

    @Test
    public void sideShadeDefaultsOnAndKeepsItsRanges() {
        assertTrue(AppTileView.Look.sideShade(null));
        assertTrue(AppTileView.Look.sideShade(json("\"false\"")));
        assertFalse(AppTileView.Look.sideShade(json("false")));

        assertEquals(1f, AppTileView.Look.sideShadeOpacity(null), 0f);
        assertEquals(1f, AppTileView.Look.sideShadeOpacity(json("\"0.5\"")), 0f);
        assertEquals(0f, AppTileView.Look.sideShadeOpacity(json("-1")), 0f);
        assertEquals(1f, AppTileView.Look.sideShadeOpacity(json("2")), 0f);
        assertEquals(0.35f, AppTileView.Look.sideShadeOpacity(json("0.35")), 0f);

        assertEquals(1f, AppTileView.Look.sideShadeExtent(null), 0f);
        assertEquals(0.2f, AppTileView.Look.sideShadeExtent(json("0.01")), 0f);
        assertEquals(1f, AppTileView.Look.sideShadeExtent(json("5")), 0f);
        assertEquals(0.6f, AppTileView.Look.sideShadeExtent(json("0.6")), 0f);
    }

    @Test
    public void footerRuleAutoReservesTheBadgeOnlyWhenDrawn() {
        float w = 400f, ch = 200f, slant = 48f;
        float cardEdge = w - slant * 0.3f;
        assertEquals(cardEdge - ch * 0.26f,
                AppTileView.Look.footerRuleEnd(w, ch, slant, true, -1), 0.001f);
        assertEquals(cardEdge,
                AppTileView.Look.footerRuleEnd(w, ch, slant, false, -1), 0.001f);
        assertEquals(cardEdge - 25f,
                AppTileView.Look.footerRuleEnd(w, ch, slant, true, 25), 0.001f);
        assertEquals(cardEdge - 25f,
                AppTileView.Look.footerRuleEnd(w, ch, slant, false, 25), 0.001f);
    }

    @Test
    public void sideShadeFadesToTransparentAtItsDrawEdge() {
        assertEquals(400f, AppTileView.Look.sideShadeEdge(400f, 1f), 0.001f);
        assertEquals(200f, AppTileView.Look.sideShadeEdge(400f, 0.5f), 0.001f);
        assertEquals(80f, AppTileView.Look.sideShadeEdge(400f, 0.01f), 0.001f);
        assertEquals(0x90, AppTileView.Look.sideShadeStartAlpha(1f));
        assertEquals(0x48, AppTileView.Look.sideShadeStartAlpha(0.5f));
        assertEquals(0, AppTileView.Look.sideShadeStartAlpha(0f));
        assertEquals(0, AppTileView.Look.SIDE_SHADE_END_ALPHA);
        assertTrue(AppTileView.Look.sideShadeEdge(400f, 0.5f) < 400f);
    }

    @Test
    public void cacheSignatureChangesWithEveryDecorationProp() {
        JsonObject base = new JsonObject();
        base.addProperty("showIndexBadge", true);
        base.addProperty("footerRuleInset", -1);
        base.addProperty("sideShade", true);
        String reference = AppTileView.Look.signature("shard", 2, 0xFF112233, 72f, false, base.asMap());
        assertEquals(reference, AppTileView.Look.signature("shard", 2, 0xFF112233, 72f, false, base.asMap()));

        String[] props = {
                "showIndexBadge", "showIcon", "showTitle", "titleSize", "captionSize",
                "iconOffsetX", "titleOffsetX", "captionOffsetX", "titleMaxLines", "titleLineSpacing",
                "footerRuleInset", "footerRuleThickness", "footerRuleColor", "footerRuleOpacity",
                "sideShade", "sideShadeOpacity", "sideShadeExtent",
                "reflection", "reflectionHeight", "reflectionGap", "reflectionOpacity",
                "rim", "rimOpacity", "watermark", "watermarkOpacity", "watermarkAngle",
                "watermarkSize", "watermarkX", "watermarkY", "hexOrnament", "hexOpacity",
                "hexColor", "hexSize", "art", "artHeight", "artOpacity", "artDissolve",
                "titleShadow", "titleShadowOpacity", "tileCaption", "iconFrame",
        };
        for (String prop : props) {
            JsonObject changed = base.deepCopy();
            if (prop.endsWith("Opacity") || prop.equals("sideShadeExtent")) {
                changed.addProperty(prop, 0.5);
            } else if (prop.equals("footerRuleColor") || prop.equals("hexColor")) {
                changed.addProperty(prop, "#FF0000");
            } else if (prop.equals("tileCaption")) {
                changed.addProperty(prop, "x");
            } else {
                changed.addProperty(prop, 1);
            }
            assertNotEquals(prop, reference,
                    AppTileView.Look.signature("shard", 2, 0xFF112233, 72f, false, changed.asMap()));
        }
        assertNotEquals(reference, AppTileView.Look.signature("shard", 2, 0xFF112233, 72f, true, base.asMap()));
        assertNotEquals(reference, AppTileView.Look.signature("shard", 2, 0xFF112233, 80f, false, base.asMap()));
        assertNotEquals(reference, AppTileView.Look.signature("shard", 3, 0xFF112233, 72f, false, base.asMap()));
        assertNotEquals(reference, AppTileView.Look.signature("shard", 2, 0xFF445566, 72f, false, base.asMap()));
    }
}
