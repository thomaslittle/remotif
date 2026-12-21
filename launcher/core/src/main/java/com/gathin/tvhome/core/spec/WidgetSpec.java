package com.gathin.tvhome.core.spec;

import java.util.List;

public record WidgetSpec(
        String typeName,
        String title,
        int minWidth,
        int minHeight,
        boolean focusable,
        boolean focusScope,
        Axis axis,
        List<PropertySpec> properties) {}
