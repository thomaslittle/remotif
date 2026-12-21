package com.gathin.tvhome.design.widgets;

import com.gathin.tvhome.design.DesignWidget;

import java.util.Map;

/**
 * Time, text, geometry and app widgets: clock, date, greeting, text, quote, divider, shape,
 * calendar, progress, worldclock, dock, applist, system, and the script-defined canvas.
 */
public final class CoreWidgets {
    private CoreWidgets() {}

    public static void register(Map<String, DesignWidget.Factory> factories) {
        factories.put("clock", ClockWidget::create);
        factories.put("date", TextWidgets::date);
        factories.put("greeting", TextWidgets::greeting);
        factories.put("text", TextWidgets::text);
        factories.put("quote", TextWidgets::quote);
        factories.put("divider", GeometryWidgets::divider);
        factories.put("shape", GeometryWidgets::shape);
        factories.put("canvas", CanvasWidget::create);
        factories.put("calendar", CalendarWidget::create);
        factories.put("hardware", HardwareWidget::create);
        factories.put("progress", ProgressWidget::create);
        factories.put("worldclock", WorldClockWidget::create);
        factories.put("dock", AppWidgets::dock);
        factories.put("applist", AppWidgets::applist);
        factories.put("system", SystemWidget::create);
    }
}
