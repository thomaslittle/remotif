package com.gathin.tvhome.design.apps;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.util.List;
import org.junit.jupiter.api.Test;

public final class DesignAppEditTest {
    private static final String DOC = "{\"schemaVersion\":1,\"theme\":{\"name\":\"keep\"},"
            + "\"surfaces\":{\"home\":{\"widgets\":["
            + "{\"id\":\"apps\",\"type\":\"applist\",\"props\":{\"pinned\":[\"a\"],\"exclude\":[\"z\"],\"spacing\":18}},"
            + "{\"id\":\"dock\",\"type\":\"dock\",\"props\":{\"apps\":[\"a\",\"b\"],\"showAll\":true}}"
            + "]}}}";

    @Test public void appListMovePreservesEverythingElse() {
        String next = DesignAppEdit.apply(DOC, "apps", true, List.of("b", "a", "c"), null);
        assertNotNull(next);
        JsonObject root = JsonParser.parseString(next).getAsJsonObject();
        assertEquals("keep", root.getAsJsonObject("theme").get("name").getAsString());
        JsonObject props = root.getAsJsonObject("surfaces").getAsJsonObject("home")
                .getAsJsonArray("widgets").get(0).getAsJsonObject().getAsJsonObject("props");
        assertEquals(18, props.get("spacing").getAsInt());
        assertEquals("[\"b\",\"a\",\"c\"]", props.get("pinned").toString());
        assertEquals("[\"z\"]", props.get("exclude").toString());
    }

    @Test public void removeExcludesWithoutDuplicatingAndKeepsRecovery() {
        String next = DesignAppEdit.apply(DOC, "apps", true, List.of("a", "b"), "b");
        assertNotNull(next);
        JsonObject props = JsonParser.parseString(next).getAsJsonObject()
                .getAsJsonObject("surfaces").getAsJsonObject("home")
                .getAsJsonArray("widgets").get(0).getAsJsonObject().getAsJsonObject("props");
        assertTrue(props.getAsJsonArray("exclude").toString().contains("\"b\""));
        String again = DesignAppEdit.apply(next, "apps", true, List.of("a", "b"), "b");
        assertNotNull(again);
        long count = JsonParser.parseString(again).getAsJsonObject()
                .getAsJsonObject("surfaces").getAsJsonObject("home")
                .getAsJsonArray("widgets").get(0).getAsJsonObject().getAsJsonObject("props")
                .getAsJsonArray("exclude").asList().stream().filter(e -> e.getAsString().equals("b")).count();
        assertEquals(1, count, "a removed app must not be duplicated");
    }

    @Test public void dockMoveIsExplicitAndUnknownWidgetIsRejected() {
        String next = DesignAppEdit.apply(DOC, "dock", false, List.of("c", "b"), null);
        assertNotNull(next);
        JsonObject props = JsonParser.parseString(next).getAsJsonObject()
                .getAsJsonObject("surfaces").getAsJsonObject("home")
                .getAsJsonArray("widgets").get(1).getAsJsonObject().getAsJsonObject("props");
        assertEquals("[\"c\",\"b\"]", props.get("apps").toString());
        assertEquals(false, props.get("showAll").getAsBoolean());
        assertNull(DesignAppEdit.apply(DOC, "missing", true, List.of("a"), null));
    }
}
