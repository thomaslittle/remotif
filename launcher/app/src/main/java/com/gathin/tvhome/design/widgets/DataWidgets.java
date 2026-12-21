package com.gathin.tvhome.design.widgets;

import com.gathin.tvhome.design.DesignWidget;

import java.util.Map;

/**
 * Network and astronomy widgets: weather, forecast, moon, sun, onthisday, headlines, quakes,
 * iss, caption, image.
 */
public final class DataWidgets {
    private DataWidgets() {}

    public static void register(Map<String, DesignWidget.Factory> factories) {
        factories.put("weather", WeatherWidget::new);
        factories.put("radar", RadarWidget::new);
        factories.put("spectrum", SpectrumWidget::create);
        factories.put("forecast", ForecastWidget::new);
        factories.put("moon", MoonWidget::new);
        factories.put("sun", SunWidget::new);
        factories.put("onthisday", OnThisDayWidget::new);
        factories.put("headlines", HeadlinesWidget::new);
        factories.put("quakes", QuakesWidget::new);
        factories.put("iss", IssWidget::new);
        factories.put("caption", CaptionWidget::new);
        factories.put("image", ImageWidget::new);
    }
}
