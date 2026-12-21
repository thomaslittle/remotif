package com.gathin.tvhome.core.doc;

import com.gathin.tvhome.core.spec.Axis;
import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.Strictness;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Function;

/** Explicit JSON parsing keeps additional properties on every modelled object. */
public final class DocumentLoader {
    private static final Gson JSON = new GsonBuilder().setStrictness(Strictness.STRICT).create();

    private DocumentLoader() {}

    public static ThemeDocument load(String json) {
        try {
            Fields root = new Fields(JSON.fromJson(json, JsonObject.class));
            int version = integer(root.required("schemaVersion"));
            Map<String, Surface> surfaces = keyed(root.required("surfaces"), DocumentLoader::surface);
            Theme theme = theme(root.objectOrEmpty("theme"));
            Focus focus = focus(root.objectOrEmpty("focus"));
            List<Source> sources = items(root.arrayOrEmpty("sources"), DocumentLoader::source);
            return new ThemeDocument(version, surfaces, theme, focus, sources, root.extra());
        } catch (RuntimeException error) {
            throw new DocError("Cannot load theme document: " + error.getMessage(), error);
        }
    }

    private static Surface surface(JsonElement value) {
        Fields fields = new Fields(value);
        JsonElement background = fields.take("background");
        Background bg = background == null ? null : background(background);
        List<WidgetNode> widgets = items(fields.arrayOrEmpty("widgets"), DocumentLoader::widget);
        return new Surface(bg, widgets, fields.extra());
    }

    private static Background background(JsonElement value) {
        Fields fields = new Fields(value);
        String source = string(fields.required("source"));
        JsonElement fit = fields.take("fit");
        JsonElement scrim = fields.take("scrim");
        return new Background(source, fit == null ? null : string(fit),
                scrim == null ? null : number(scrim), fields.extra());
    }

    private static WidgetNode widget(JsonElement value) {
        Fields fields = new Fields(value);
        String id = string(fields.required("id"));
        String type = string(fields.required("type"));
        JsonElement rectValue = fields.take("rect");
        JsonObject rawRect = rectValue == null || rectValue.isJsonNull() ? null : rectValue.getAsJsonObject();
        Rect rect = null;
        if (rawRect != null) {
            Fields r = new Fields(rawRect);
            rect = new Rect(integer(r.required("x")), integer(r.required("y")),
                    integer(r.required("w")), integer(r.required("h")));
        }
        Map<String, JsonElement> props = keyed(fields.objectOrEmpty("props"), JsonElement::deepCopy);
        Map<String, JsonElement> style = keyed(fields.objectOrEmpty("style"), JsonElement::deepCopy);
        boolean focusable = fields.bool("focusable", false);
        boolean focusScope = fields.bool("focusScope", false);
        JsonElement axisValue = fields.take("axis");
        Axis axis = axisValue == null || axisValue.isJsonNull() ? null : Axis.fromWire(string(axisValue));
        boolean visible = fields.bool("visible", true);
        boolean locked = fields.bool("locked", false);
        JsonElement z = fields.take("z");
        return new WidgetNode(id, type, rect, props, style, focusable, focusScope, axis,
                visible, locked, z == null ? 0 : integer(z), fields.extra(), rawRect);
    }

    private static Theme theme(JsonElement value) {
        Fields fields = new Fields(value);
        Map<String, FontSpec> fonts = keyed(fields.objectOrEmpty("fonts"), fontValue -> {
            Fields font = new Fields(fontValue);
            String family = string(font.required("family"));
            return new FontSpec(family, font.extra());
        });
        Map<String, String> colors = keyed(fields.objectOrEmpty("colors"), DocumentLoader::string);
        return new Theme(fonts, colors, fields.extra());
    }

    private static Focus focus(JsonElement value) {
        Fields fields = new Fields(value);
        JsonElement initial = fields.take("initial");
        JsonElement rest = fields.take("rest");
        List<Override> overrides = items(fields.arrayOrEmpty("overrides"), overrideValue -> {
            Fields override = new Fields(overrideValue);
            String from = string(override.required("from"));
            String dir = string(override.required("dir"));
            String to = string(override.required("to"));
            return new Override(from, dir, to, override.extra());
        });
        return new Focus(initial == null || initial.isJsonNull() ? null : string(initial), overrides,
                rest != null && rest.isJsonPrimitive() && rest.getAsJsonPrimitive().isBoolean() && rest.getAsBoolean(),
                fields.extra());
    }

    private static Source source(JsonElement value) {
        Fields fields = new Fields(value);
        String id = string(fields.required("id"));
        String type = string(fields.required("type"));
        return new Source(id, type, fields.extra());
    }

    private static String string(JsonElement value) {
        if (!value.isJsonPrimitive() || !value.getAsJsonPrimitive().isString()) {
            throw new IllegalArgumentException("expected a string");
        }
        return value.getAsString();
    }

    private static double number(JsonElement value) {
        if (!value.isJsonPrimitive() || !value.getAsJsonPrimitive().isNumber()) {
            throw new IllegalArgumentException("expected a number");
        }
        return value.getAsDouble();
    }

    private static int integer(JsonElement value) {
        number(value);
        return value.getAsBigDecimal().intValueExact();
    }

    private static <T> Map<String, T> keyed(JsonElement value, Function<JsonElement, T> parse) {
        Map<String, T> result = new LinkedHashMap<>();
        value.getAsJsonObject().entrySet().forEach(entry -> result.put(entry.getKey(), parse.apply(entry.getValue())));
        return Map.copyOf(result);
    }

    private static <T> List<T> items(JsonElement value, Function<JsonElement, T> parse) {
        List<T> result = new ArrayList<>();
        value.getAsJsonArray().forEach(item -> result.add(parse.apply(item)));
        return List.copyOf(result);
    }

    static JsonObject object(Map<String, JsonElement> entries) {
        JsonObject object = new JsonObject();
        entries.forEach((key, value) -> object.add(key, value.deepCopy()));
        return object;
    }

    static <T> JsonArray array(List<T> values, Function<T, JsonElement> write) {
        JsonArray array = new JsonArray();
        values.forEach(value -> array.add(write.apply(value)));
        return array;
    }

    /** Consume known fields; all remaining fields belong to additionalProperties. */
    private static final class Fields {
        private final JsonObject remaining;

        Fields(JsonElement value) {
            remaining = value.getAsJsonObject().deepCopy();
        }

        JsonElement take(String key) {
            return remaining.remove(key);
        }

        JsonElement required(String key) {
            JsonElement value = take(key);
            if (value == null) throw new IllegalArgumentException("missing \"" + key + "\"");
            return value;
        }

        JsonElement objectOrEmpty(String key) {
            JsonElement value = take(key);
            return value == null ? new JsonObject() : value;
        }

        JsonElement arrayOrEmpty(String key) {
            JsonElement value = take(key);
            return value == null ? new JsonArray() : value;
        }

        boolean bool(String key, boolean fallback) {
            JsonElement value = take(key);
            if (value == null) return fallback;
            if (!value.isJsonPrimitive() || !value.getAsJsonPrimitive().isBoolean()) {
                throw new IllegalArgumentException("expected a boolean for \"" + key + "\"");
            }
            return value.getAsBoolean();
        }

        Map<String, JsonElement> extra() {
            return keyed(remaining, JsonElement::deepCopy);
        }
    }
}
