package com.gathin.tvhome.core.focus;

import static org.junit.jupiter.api.Assertions.assertEquals;

import com.gathin.tvhome.core.doc.DocumentLoader;
import com.gathin.tvhome.core.doc.ThemeDocument;
import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.core.geom.Dir;
import com.gathin.tvhome.core.geom.Geometry;
import com.gathin.tvhome.core.spec.Axis;
import com.gathin.tvhome.core.spec.WidgetSpec;
import com.gathin.tvhome.core.spec.WidgetSpecs;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Map;
import java.util.Optional;
import org.junit.jupiter.api.Test;

class FocusEngineTest {
    private static final Path FIXTURES = Path.of("../../schema/fixtures/focus");

    @Test
    void everyFocusFixtureMatchesItsExpectedTarget() throws IOException {
        var specs = WidgetSpecs.load(Path.of("../../schema/widgets"));
        for (String name : new String[] {"grid", "tie", "none", "overrides"}) {
            var fixture = fixture(name);
            var doc = DocumentLoader.load(fixture.get("document").toString());
            assertTargets(doc, fixture.getAsJsonObject("device").get("width").getAsInt(),
                    specs, fixture.getAsJsonArray("expected"), fixture.get("name").getAsString());
        }
    }

    @Test
    void initialFocusPrefersTheNamedWidgetThenDocumentOrder() throws IOException {
        var fixture = fixture("overrides");
        var doc = DocumentLoader.load(fixture.get("document").toString());
        assertEquals(optionalString(fixture.get("expectedInitial")),
                FocusEngine.initialFocus(doc, "home"));

        var named = fixture.getAsJsonObject("cases").getAsJsonObject("named-initial");
        doc = DocumentLoader.load(named.get("document").toString());
        assertEquals(optionalString(named.getAsJsonObject("expected").get("initial")),
                FocusEngine.initialFocus(doc, "home"));
    }

    @Test
    void aFocusScopeIsSkippedByItsOwnAxis() throws IOException {
        var specs = WidgetSpecs.load(Path.of("../../schema/widgets"));
        var fixture = fixture("overrides");
        var scope = fixture.getAsJsonObject("cases").getAsJsonObject("horizontal-scope");
        var doc = DocumentLoader.load(scope.get("document").toString());
        assertTargets(doc, fixture.getAsJsonObject("device").get("width").getAsInt(),
                specs, scope.getAsJsonObject("expected").getAsJsonArray("targets"),
                "horizontal-scope");
    }

    private static JsonObject fixture(String name) throws IOException {
        return JsonParser.parseString(Files.readString(FIXTURES.resolve(name + ".json")))
                .getAsJsonObject();
    }

    private static Optional<String> optionalString(JsonElement value) {
        return value.isJsonNull() ? Optional.empty() : Optional.of(value.getAsString());
    }

    private static void assertTargets(ThemeDocument doc, int deviceWidth,
            Map<String, WidgetSpec> specs, JsonArray expected, String name) {
        var rects = Geometry.scaleSurface(doc, "home", deviceWidth, specs);
        // The map is for lookup; eligible document order controls candidates and ties.
        var order = doc.widgets("home").stream()
                .filter(widget -> widget.visible() && widget.focusable())
                .map(WidgetNode::id).toList();
        for (var row : expected) {
            var target = row.getAsJsonObject();
            String from = target.get("from").getAsString();
            var dir = Dir.fromWire(target.get("dir").getAsString());
            var focused = doc.widgets("home").stream()
                    .filter(widget -> widget.id().equals(from)).findFirst().orElseThrow();
            var scopeAxis = focused.focusScope() ? Optional.ofNullable(focused.axis())
                    : Optional.<Axis>empty();
            assertEquals(optionalString(target.get("to")),
                    FocusEngine.focusTarget(from, dir, scopeAxis, rects, order,
                            doc.focus().overrides()), name + ": " + from + " " + dir);
        }
    }
}
