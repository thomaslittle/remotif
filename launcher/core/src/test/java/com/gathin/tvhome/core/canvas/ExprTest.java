package com.gathin.tvhome.core.canvas;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.nio.file.Files;
import java.nio.file.Path;
import org.junit.jupiter.api.Test;

class ExprTest {
    private static final Path FIXTURE = Path.of("../../schema/fixtures/canvas/expressions.json").toAbsolutePath().normalize();

    private static Expr.Env env(JsonObject vars) {
        return name -> vars == null ? null : Expr.norm(vars.get(name));
    }

    @Test
    void everySharedCaseAgrees() throws Exception {
        JsonObject root = JsonParser.parseString(Files.readString(FIXTURE)).getAsJsonObject();
        int checked = 0;
        for (JsonElement el : root.getAsJsonArray("cases")) {
            JsonObject c = el.getAsJsonObject();
            String source = c.get("expr").getAsString();
            if (c.has("error")) {
                assertThrows(Expr.ParseException.class, () -> Expr.parse(source), source);
            } else {
                Object got = Expr.parse(source).eval(env(c.has("env") ? c.getAsJsonObject("env") : null));
                Object want = c.has("expect") ? Expr.norm(c.get("expect")) : null;
                if (want instanceof Double w && got instanceof Double g) {
                    assertEquals(w, g, 1e-9, source);
                } else {
                    assertEquals(want, got, source);
                }
            }
            checked++;
        }
        assertTrue(checked > 80, "fixture has cases");
    }

    @Test
    void functionTableMatchesTheSharedDefinition() throws Exception {
        Path file = Path.of("../../schema/canvas/functions.json").toAbsolutePath().normalize();
        com.google.gson.JsonArray shared = JsonParser.parseString(Files.readString(file)).getAsJsonObject().getAsJsonArray("functions");
        java.util.Map<String, int[]> mine = Functions.arities();
        assertEquals(shared.size(), mine.size(), "function count");
        for (JsonElement el : shared) {
            JsonObject f = el.getAsJsonObject();
            int[] have = mine.get(f.get("name").getAsString());
            assertTrue(have != null, "missing " + f.get("name"));
            assertEquals(f.get("min").getAsInt(), have[0], f.get("name").getAsString() + " min");
            assertEquals(f.get("max").getAsInt(), have[1], f.get("name").getAsString() + " max");
        }
    }

    @Test
    void recordsTheIdentifiersAnExpressionReads() {
        Expr e = Expr.parse("data.price * scale + max(a, 2)");
        assertEquals(java.util.List.of("data", "scale", "a"), e.identifiers);
    }

    @Test
    void unknownNamesEvaluateToNullNotAnError() {
        assertNull(Expr.parse("nothing").eval(name -> null));
        assertEquals(0.0, Expr.num(Expr.parse("nothing + 0").eval(name -> null)));
    }

    @Test
    void refusesRunawayInput() {
        assertThrows(Expr.ParseException.class, () -> Expr.parse("(".repeat(60) + "1" + ")".repeat(60)));
        assertThrows(Expr.ParseException.class, () -> Expr.parse("1+".repeat(1500) + "1"));
    }
}
