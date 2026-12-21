package com.gathin.tvhome.core.spec;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.google.gson.JsonPrimitive;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.stream.Stream;

public final class WidgetSpecs {
    private WidgetSpecs() {}

    public static Map<String, WidgetSpec> load(Path dir) {
        List<Path> files;
        try (Stream<Path> entries = Files.list(dir)) {
            files = entries.filter(p -> p.getFileName().toString().endsWith(".json")).sorted().toList();
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }

        Map<String, WidgetSpec> specs = new TreeMap<>();
        for (Path file : files) {
            WidgetSpec spec = parse(file);
            specs.put(spec.typeName(), spec);
        }
        return specs;
    }

    public static JsonElement normalize(Map<String, WidgetSpec> specs) {
        JsonObject out = new JsonObject();
        for (Map.Entry<String, WidgetSpec> entry : new TreeMap<>(specs).entrySet()) {
            WidgetSpec spec = entry.getValue();

            JsonObject minSize = new JsonObject();
            minSize.addProperty("w", spec.minWidth());
            minSize.addProperty("h", spec.minHeight());

            JsonArray properties = new JsonArray();
            for (PropertySpec property : spec.properties()) {
                JsonObject p = new JsonObject();
                p.addProperty("name", property.name());
                p.addProperty("kind", property.kind().wire());
                p.add("default", property.defaultValue());
                properties.add(p);
            }

            JsonObject o = new JsonObject();
            o.add("minSize", minSize);
            o.addProperty("focusable", spec.focusable());
            o.addProperty("focusScope", spec.focusScope());
            o.add("axis", spec.axis() == null ? JsonNull.INSTANCE : new JsonPrimitive(spec.axis().wire()));
            o.add("properties", properties);
            out.add(entry.getKey(), o);
        }
        return out;
    }

    public static Map<String, Object> defaults(WidgetSpec spec) {
        Map<String, Object> defaults = new LinkedHashMap<>();
        for (PropertySpec property : spec.properties()) {
            defaults.put(property.name(), toJava(property.kind(), property.defaultValue()));
        }
        return defaults;
    }

    private static Object toJava(PropertyKind kind, JsonElement value) {
        return switch (kind) {
            case BOOL -> value.getAsBoolean();
            case INT -> value.getAsInt();
            case DOUBLE -> value.getAsDouble();
            case STR, ENUM, COLOR_TOKEN, FONT_TOKEN -> value.getAsString();
            case ID_LIST, STR_LIST -> {
                List<String> items = new ArrayList<>();
                for (JsonElement item : value.getAsJsonArray()) {
                    items.add(item.getAsString());
                }
                yield List.copyOf(items);
            }
        };
    }

    private static WidgetSpec parse(Path file) {
        try {
            JsonObject root = JsonParser.parseString(Files.readString(file)).getAsJsonObject();
            JsonObject minSize = required(root, "minSize").getAsJsonObject();
            JsonElement axis = required(root, "axis");
            List<PropertySpec> properties = new ArrayList<>();
            for (JsonElement item : required(root, "properties").getAsJsonArray()) {
                JsonObject p = item.getAsJsonObject();
                properties.add(new PropertySpec(
                        required(p, "name").getAsString(),
                        PropertyKind.fromWire(required(p, "kind").getAsString()),
                        required(p, "default")));
            }

            return new WidgetSpec(
                    required(root, "type").getAsString(),
                    required(root, "title").getAsString(),
                    required(minSize, "w").getAsInt(),
                    required(minSize, "h").getAsInt(),
                    required(root, "focusable").getAsBoolean(),
                    required(root, "focusScope").getAsBoolean(),
                    axis.isJsonNull() ? null : Axis.fromWire(axis.getAsString()),
                    List.copyOf(properties));
        } catch (IOException | RuntimeException e) {
            throw new IllegalStateException(file + ": " + e.getMessage(), e);
        }
    }

    private static JsonElement required(JsonObject object, String key) {
        JsonElement value = object.get(key);
        if (value == null) {
            throw new IllegalArgumentException("missing \"" + key + "\"");
        }
        return value;
    }
}