package com.gathin.tvhome.design;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.widgets.CoreWidgets;
import com.gathin.tvhome.design.widgets.DataWidgets;

import java.util.HashMap;
import java.util.Map;

/** Widget type registry. Core (time, text, shapes, apps) and data widgets register separately. */
public final class Widgets {
    private static final Map<String, DesignWidget.Factory> FACTORIES = new HashMap<>();

    static {
        CoreWidgets.register(FACTORIES);
        DataWidgets.register(FACTORIES);
    }

    private Widgets() {}

    /** Null when the type is unknown; the host then draws nothing for that node. */
    public static DesignWidget create(WidgetNode node, DesignContext ctx) {
        DesignWidget.Factory factory = FACTORIES.get(node.typeName());
        return factory == null ? null : factory.create(node, new Style(node, ctx), ctx);
    }

    public static boolean supports(String type) {
        return FACTORIES.containsKey(type);
    }
}
