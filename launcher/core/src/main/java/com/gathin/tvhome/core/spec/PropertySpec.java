package com.gathin.tvhome.core.spec;

import com.google.gson.JsonElement;

public record PropertySpec(String name, PropertyKind kind, JsonElement defaultValue) {}
