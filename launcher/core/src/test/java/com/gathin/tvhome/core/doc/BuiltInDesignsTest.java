package com.gathin.tvhome.core.doc;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.gathin.tvhome.core.spec.WidgetSpecs;
import com.google.gson.JsonElement;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.stream.Collectors;
import java.util.stream.Stream;
import org.junit.jupiter.api.Test;

/** Java mirror of editor/crates/tvcore/tests/designs.rs: built-in designs stay loadable and well-formed. */
class BuiltInDesignsTest {
    private static final Path DESIGNS = Path.of("../../schema/designs").toAbsolutePath().normalize();
    private static final Path WIDGETS = Path.of("../../schema/widgets").toAbsolutePath().normalize();
    private static final Set<String> FAMILIES = Set.of("Outfit", "Anton", "Archivo Black", "Montserrat", "Oswald",
            "League Spartan", "Barlow Condensed", "Lilita One", "Jaro", "Geist", "Instrument Serif", "Rethink Sans",
            "Inter", "Poppins", "Fraunces", "IBM Plex Mono", "Space Grotesk", "JetBrains Mono", "Bebas Neue",
            "Bricolage Grotesque", "Syne", "Cormorant Garamond", "Unbounded");
    private static final int MAX_BYTES = 49_152;

    @Test
    void builtInDesignsLoadWithKnownWidgetsFontsAndTokens() throws IOException {
        var specs = WidgetSpecs.load(WIDGETS);
        List<Path> files;
        try (Stream<Path> listing = Files.list(DESIGNS)) {
            files = listing.filter(p -> p.toString().endsWith(".json")).sorted().collect(Collectors.toList());
        }
        assertEquals(21, files.size(), "twenty-one built-in designs");
        Set<String> names = new HashSet<>();
        for (Path file : files) {
            String stem = file.getFileName().toString().replaceFirst("\\.json$", "");
            String json = Files.readString(file);
            String compact = JsonParser.parseString(json).toString();
            assertTrue(compact.getBytes(StandardCharsets.UTF_8).length <= MAX_BYTES, stem + " exceeds the transport limit");

            ThemeDocument doc = DocumentLoader.load(json);
            assertEquals(1, doc.schemaVersion(), stem);
            JsonElement meta = doc.extra().get("meta");
            assertNotNull(meta, stem + ": meta");
            assertEquals(stem, meta.getAsJsonObject().get("id").getAsString(), stem + ": meta.id matches file name");
            assertTrue(names.add(meta.getAsJsonObject().get("name").getAsString()), stem + ": unique name");
            for (FontSpec font : doc.theme().fonts().values()) {
                assertTrue(FAMILIES.contains(font.family()), stem + ": " + font.family());
            }
            for (String color : doc.theme().colors().values()) {
                assertTrue(color.length() == 9 && color.startsWith("#"), stem + ": " + color);
            }
            Set<String> sourceIds = doc.sources().stream().map(Source::id).collect(Collectors.toSet());

            for (String surfaceName : List.of("home", "screensaver")) {
                Surface surface = doc.surface(surfaceName).orElse(null);
                assertNotNull(surface, stem + ": " + surfaceName);
                Set<String> ids = new HashSet<>();
                for (WidgetNode widget : surface.widgets()) {
                    assertTrue(ids.add(widget.id()), stem + ": duplicate " + widget.id());
                    assertTrue(specs.containsKey(widget.typeName()), stem + ": no spec for " + widget.typeName());
                    Rect rect = widget.rect();
                    assertNotNull(rect, stem + ": designs place every widget");
                    assertTrue(rect.w() > 0 && rect.h() > 0, stem + ": " + widget.id() + " has no area");
                    for (String key : List.of("font", "font2")) {
                        String token = string(widget.style().get(key));
                        if (token != null) assertTrue(doc.theme().fonts().containsKey(token), stem + ": font " + token);
                    }
                    for (String key : List.of("color", "muted", "accent", "background", "border")) {
                        String token = string(widget.style().get(key));
                        if (token != null) {
                            assertTrue(token.startsWith("#") || doc.theme().colors().containsKey(token),
                                    stem + ": " + widget.id() + " color token " + token);
                        }
                    }
                    for (String key : List.of("src", "source")) {
                        String id = string(widget.props().get(key));
                        // brand:mark is the launcher-bundled Remotif mark, not a declared source.
                        if (id != null && !widget.typeName().equals("headlines") && !id.equals("brand:mark")) {
                            assertTrue(sourceIds.contains(id), stem + ": source " + id);
                        }
                    }
                }
                Background background = surface.background();
                assertTrue(background != null && sourceIds.contains(background.source()),
                        stem + ": " + surfaceName + " background source");
            }
            String initial = doc.focus().initial();
            if (initial != null) {
                assertTrue(doc.widgets("home").stream().anyMatch(w -> w.id().equals(initial) && w.focusable()),
                        stem + ": focus.initial " + initial + " is a focusable home widget");
            }
        }
    }

    private static String string(JsonElement value) {
        return value != null && value.isJsonPrimitive() && value.getAsJsonPrimitive().isString() ? value.getAsString() : null;
    }
}
