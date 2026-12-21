package com.gathin.tvhome.core.spec;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.google.gson.JsonElement;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.Path;
import org.junit.jupiter.api.Test;

class WidgetSpecsParityTest {
    private static final Path WIDGETS = Path.of("../../schema/widgets").toAbsolutePath().normalize();
    private static final Path GOLDEN =
            Path.of("../../schema/fixtures/specs/expected-specs.json").toAbsolutePath().normalize();

    @Test
    void everySpecFileLoadsAndMatchesTheGoldenDump() {
        var specs = WidgetSpecs.load(WIDGETS);
        var golden = readJson(GOLDEN);
        assertEquals(golden, WidgetSpecs.normalize(specs));
    }

    @Test
    void dockIsAFocusScopeOnTheHorizontalAxis() {
        var specs = WidgetSpecs.load(WIDGETS);
        assertTrue(specs.get("dock").focusable());
        assertTrue(specs.get("dock").focusScope());
        assertEquals(Axis.HORIZONTAL, specs.get("dock").axis());
    }

    @Test
    void quoteSpecDefinesStaticUnfocusedTextAndAttribution() {
        var quote = WidgetSpecs.load(WIDGETS).get("quote");
        assertEquals(320, quote.minWidth());
        assertEquals(120, quote.minHeight());
        assertEquals(false, quote.focusable());
        assertEquals(false, quote.focusScope());
        assertEquals(null, quote.axis());
        assertEquals("Your quote goes here.", WidgetSpecs.defaults(quote).get("text"));
        assertEquals("", WidgetSpecs.defaults(quote).get("attribution"));
    }

    private static JsonElement readJson(Path path) {
        try {
            return JsonParser.parseString(Files.readString(path));
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }
}
