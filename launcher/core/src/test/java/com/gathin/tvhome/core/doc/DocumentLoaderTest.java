package com.gathin.tvhome.core.doc;

import static org.junit.jupiter.api.Assertions.*;

import com.gathin.tvhome.core.spec.WidgetSpecs;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import org.junit.jupiter.api.Test;

class DocumentLoaderTest {
    private static String read(String name) throws IOException {
        return Files.readString(Path.of("../../schema/fixtures/documents", name));
    }

    @Test
    void missingRectDefaultsToMinimumSizeAtOrigin() throws IOException {
        var specs = WidgetSpecs.load(Path.of("../../schema/widgets"));
        var doc = DocumentLoader.load(read("defaults-rect.json"));
        var expected = JsonParser.parseString(Files.readString(
                Path.of("../../schema/fixtures/loader/expected-default-rects.json"))).getAsJsonObject();
        assertEquals(expectedRect(expected, "text"), doc.widgets("home").get(0).resolvedRect(specs));
        assertEquals(expectedRect(expected, "clock"), doc.widgets("home").get(1).resolvedRect(specs));
    }

    private static Rect expectedRect(JsonObject expected, String type) {
        var rect = expected.getAsJsonObject(type);
        return new Rect(rect.get("x").getAsInt(), rect.get("y").getAsInt(),
                rect.get("w").getAsInt(), rect.get("h").getAsInt());
    }

    @Test
    void unsetFlagsDefaultToVisibleUnfocusedUnlockedUnscoped() throws IOException {
        var node = DocumentLoader.load(read("defaults-rect.json")).widgets("home").get(0);
        assertTrue(node.visible());
        assertFalse(node.focusable());
        assertFalse(node.focusScope());
        assertNull(node.axis());
        assertFalse(node.locked());
        assertEquals(0, node.z());
    }

    @Test
    void unknownWidgetTypeIsPreservedNotRejected() throws IOException {
        var widgets = DocumentLoader.load(read("unknown-type.json")).widgets("home");
        assertEquals("hologram", widgets.get(0).typeName());
        assertEquals(42, widgets.get(0).props().get("beamWidth").getAsInt());
    }

    @Test
    void unknownPropsAndStyleKeysSurviveARoundTrip() throws IOException {
        var doc = DocumentLoader.load(read("unknown-props.json"));
        var node = JsonParser.parseString(doc.toJson()).getAsJsonObject()
                .getAsJsonObject("surfaces").getAsJsonObject("home").getAsJsonArray("widgets")
                .get(0).getAsJsonObject();
        assertTrue(node.getAsJsonObject("props").get("futureKnob").getAsBoolean());
        assertEquals("hard", node.getAsJsonObject("style").get("shadow").getAsString());
    }

    @Test
    void unknownRootSurfaceAndWidgetKeysSurviveARoundTrip() {
        var doc = DocumentLoader.load("""
                {"schemaVersion":1,"rootKey":{"enabled":true,"version":42},
                 "surfaces":{"home":{"surfaceKey":["future",7,false],
                  "widgets":[{"id":"t","type":"text","customWidgetKey":"untouched"}]}}}
                """);
        var json = JsonParser.parseString(doc.toJson()).getAsJsonObject();
        assertEquals(JsonParser.parseString("{\"enabled\":true,\"version\":42}"), json.get("rootKey"));
        var home = json.getAsJsonObject("surfaces").getAsJsonObject("home");
        assertEquals(JsonParser.parseString("[\"future\",7,false]"), home.get("surfaceKey"));
        assertEquals("untouched", home.getAsJsonArray("widgets").get(0).getAsJsonObject()
                .get("customWidgetKey").getAsString());
    }

    @Test
    void colourTokensResolveByFieldWithADocumentedFallback() throws IOException {
        var theme = DocumentLoader.load(read("tokens.json")).theme();
        assertEquals("#FF0000FF", theme.resolveColor("#FF0000FF"));
        assertEquals("#7DD3FCFF", theme.resolveColor("accent"));
        assertEquals("#FFFFFFFF", theme.resolveColor("no.such.token"));
    }

    @Test
    void fontTokensResolveByFieldWithADocumentedFallback() throws IOException {
        var theme = DocumentLoader.load(read("tokens.json")).theme();
        assertEquals("Outfit", theme.resolveFont("display"));
        assertEquals("sans-serif", theme.resolveFont("no-such-font"));
    }

    @Test
    void unknownMembersOnEveryTypedObjectAndArbitraryStyleValuesSurvive() throws IOException {
        JsonObject input = JsonParser.parseString(read("unknown-type.json")).getAsJsonObject();
        var home = input.getAsJsonObject("surfaces").getAsJsonObject("home");
        home.add("background", JsonParser.parseString(
                "{\"source\":\"wall\",\"fit\":\"cover\",\"scrim\":0.4,\"future\":[1,null]}"));
        var node = home.getAsJsonArray("widgets").get(0).getAsJsonObject();
        node.getAsJsonObject("rect").add("future", JsonParser.parseString("{\"edge\":true}"));
        node.add("style", JsonParser.parseString("{\"effect\":{\"steps\":[1,2]},\"unset\":null}"));
        input.add("theme", JsonParser.parseString("""
                {"fonts":{"display":{"family":"Outfit","future":[1,null]}},"future":{"a":true}}
                """));
        input.add("focus", JsonParser.parseString("""
                {"initial":"x","future":true,
                 "overrides":[{"from":"x","dir":"future-direction","to":"y","future":null}]}
                """));
        input.add("sources", JsonParser.parseString("[{\"id\":\"wall\",\"type\":\"future\",\"future\":{\"a\":2}}]"));

        var doc = DocumentLoader.load(input.toString());
        var output = JsonParser.parseString(doc.toJson()).getAsJsonObject();
        var outHome = output.getAsJsonObject("surfaces").getAsJsonObject("home");
        assertEquals(home.get("background"), outHome.get("background"));
        var outNode = outHome.getAsJsonArray("widgets").get(0).getAsJsonObject();
        assertEquals(node.get("rect"), outNode.get("rect"));
        assertEquals(node.get("style"), outNode.get("style"));
        assertEquals(input.getAsJsonObject("theme").get("fonts"), output.getAsJsonObject("theme").get("fonts"));
        assertEquals(input.getAsJsonObject("theme").get("future"), output.getAsJsonObject("theme").get("future"));
        assertEquals(input.get("focus"), output.get("focus"));
        assertEquals(input.get("sources"), output.get("sources"));
        assertEquals("future-direction", doc.focus().overrides().get(0).dir());
    }

    @Test
    void optionalRootObjectsAndHomeMayBeAbsent() {
        var doc = DocumentLoader.load("{\"schemaVersion\":1,\"surfaces\":{\"screensaver\":{}}}");
        assertTrue(doc.surface("home").isEmpty());
        assertTrue(doc.widgets("home").isEmpty());
        assertTrue(doc.surface("screensaver").isPresent());
        assertTrue(doc.widgets("screensaver").isEmpty());
        assertEquals("#FFFFFFFF", doc.theme().resolveColor("missing"));
        assertEquals("sans-serif", doc.theme().resolveFont("missing"));
        assertNull(doc.focus().initial());
        assertTrue(doc.focus().overrides().isEmpty());
        assertTrue(doc.sources().isEmpty());
    }

    @Test
    void malformedJsonAndMissingRequiredFieldsProduceDocError() {
        for (String json : new String[] {"{", "[]", "{\"schemaVersion\":1}", "{\"surfaces\":{}}",
                "{\"schemaVersion\":1,\"surfaces\":{\"home\":{\"widgets\":[{\"type\":\"text\"}]}}}"}) {
            var error = assertThrows(DocError.class, () -> DocumentLoader.load(json));
            assertNotNull(error.getCause());
        }
    }

    @Test
    void nonJsonSyntaxProducesDocError() {
        for (String json : new String[] {"{schemaVersion:1,surfaces:{}}",
                "{'schemaVersion':1,'surfaces':{}}", "{\"schemaVersion\":1,/*comment*/\"surfaces\":{}}"}) {
            assertThrows(DocError.class, () -> DocumentLoader.load(json));
        }
    }
}
