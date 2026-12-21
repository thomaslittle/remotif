package com.gathin.tvhome.core.geom;

import static org.junit.jupiter.api.Assertions.assertEquals;

import com.gathin.tvhome.core.doc.DocumentLoader;
import com.gathin.tvhome.core.doc.ThemeDocument;
import com.gathin.tvhome.core.spec.WidgetSpec;
import com.gathin.tvhome.core.spec.WidgetSpecs;
import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Map;
import java.util.stream.Stream;
import org.junit.jupiter.api.Test;

class GeometryTest {
    private static final Path FIXTURES = Path.of("../../schema/fixtures");

    @Test
    void everyGeometryFixtureMatchesItsExpectedRects() throws IOException {
        var specs = WidgetSpecs.load(Path.of("../../schema/widgets"));
        try (Stream<Path> entries = Files.list(FIXTURES.resolve("geometry"))) {
            var files = entries.filter(path -> path.toString().endsWith(".json")).sorted().toList();
            assertEquals(5, files.size(), "the shared geometry corpus has five files");
            for (Path file : files) {
                var fixture = read(file);
                var doc = DocumentLoader.load(fixture.get("document").toString());
                assertRects(doc, fixture, specs, fixture.get("name").getAsString());
            }
        }
    }

    @Test
    void roundingIsHalfAwayFromZero() {
        assertEquals(3, Geometry.roundHalfAway(2.5));
        assertEquals(-53, Geometry.roundHalfAway(-52.5));
        assertEquals(2, Geometry.roundHalfAway(2.4));
        assertEquals(-2, Geometry.roundHalfAway(-2.4));
    }

    @Test
    void unknownTypeScalesWithAOneUnitMinimum() throws IOException {
        var specs = WidgetSpecs.load(Path.of("../../schema/widgets"));
        var fixture = read(FIXTURES.resolve("geometry/defaults-rect.json"));
        var unknown = fixture.getAsJsonObject("cases").getAsJsonObject("unknown-type");
        var doc = DocumentLoader.load(Files.readString(
                FIXTURES.resolve(unknown.get("documentFixture").getAsString())));
        assertRects(doc, unknown, specs, "unknown-type");
    }

    private static JsonObject read(Path path) throws IOException {
        return JsonParser.parseString(Files.readString(path)).getAsJsonObject();
    }

    private static void assertRects(ThemeDocument doc, JsonObject fixture,
            Map<String, WidgetSpec> specs, String name) {
        int deviceWidth = fixture.getAsJsonObject("device").get("width").getAsInt();
        var actual = Geometry.scaleSurface(doc, "home", deviceWidth, specs);
        JsonArray expected = fixture.getAsJsonArray("expected");
        var widgets = doc.widgets("home");
        assertEquals(expected.size(), actual.size(), name + ": all widgets placed");
        assertEquals(expected.size(), widgets.size(), name);

        // Always retrieve keyed results in document order, as focus will do.
        for (int i = 0; i < widgets.size(); i++) {
            var widget = widgets.get(i);
            var row = expected.get(i).getAsJsonObject();
            assertEquals(row.get("id").getAsString(), widget.id(), name + ": document order");
            var rect = new DeviceRect(row.get("left").getAsInt(), row.get("top").getAsInt(),
                    row.get("width").getAsInt(), row.get("height").getAsInt());
            assertEquals(rect, actual.get(widget.id()), name + ": " + widget.id());

            var spec = specs.get(widget.typeName());
            int minWidth = spec == null ? 1 : spec.minWidth();
            int minHeight = spec == null ? 1 : spec.minHeight();
            assertEquals(rect, Geometry.scaleRect(widget.resolvedRect(specs), deviceWidth,
                    minWidth, minHeight), name + ": scaleRect " + widget.id());
        }
    }
}
