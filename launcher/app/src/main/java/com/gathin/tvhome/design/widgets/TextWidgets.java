package com.gathin.tvhome.design.widgets;

import android.view.View;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DesignWidget;
import com.gathin.tvhome.design.Style;

import java.time.LocalDate;
import java.time.LocalTime;
import java.time.format.DateTimeFormatter;
import java.util.Collections;
import java.util.List;
import java.util.Locale;

/** {@code date}, {@code greeting}, {@code text} and {@code quote}. */
final class TextWidgets {
    private TextWidgets() {}

    static DesignWidget date(WidgetNode node, Style style, DesignContext ctx) {
        DateTimeFormatter pattern;
        try {
            pattern = DateTimeFormatter.ofPattern(style.prop("pattern", "EEEE d MMMM"), Locale.getDefault());
        } catch (IllegalArgumentException e) {
            pattern = DateTimeFormatter.ofPattern("EEEE d MMMM", Locale.getDefault());
        }
        final DateTimeFormatter format = pattern;
        return new Line(ctx, style, TickingWidget.Rate.MINUTE, () -> format.format(LocalDate.now()), 1);
    }

    static DesignWidget greeting(WidgetNode node, Style style, DesignContext ctx) {
        return new Line(ctx, style, TickingWidget.Rate.MINUTE, () -> {
            String part = Placeholders.dayPart(LocalTime.now().getHour());
            // A previewed night or dusk greets like one, matching the sky.
            String light = com.gathin.tvhome.design.shader.Atmosphere.preview(
                    ctx.android().getContentResolver(), com.gathin.tvhome.design.shader.Atmosphere.DAYLIGHT_SETTING);
            if ("night".equals(light) || "dusk".equals(light)) part = "evening";
            String fallback = switch (part) {
                case "morning" -> "Good morning";
                case "afternoon" -> "Good afternoon";
                case "evening" -> "Good evening";
                default -> "Good night";
            };
            String name = style.prop("name", "").trim();
            String greeting = style.prop(part, fallback);
            return name.isEmpty() ? greeting : greeting + ", " + name;
        }, 1);
    }

    static DesignWidget text(WidgetNode node, Style style, DesignContext ctx) {
        String text = style.prop("text", "");
        int maxLines = Math.max(0, style.prop("maxLines", 0));
        boolean dynamic = Placeholders.has(text);
        return new Line(ctx, style, dynamic ? TickingWidget.Rate.MINUTE : TickingWidget.Rate.NONE, () -> {
            if (!dynamic) return text;
            DesignContext.Place place = style.place();
            return Placeholders.apply(text, LocalDate.now(), place == null ? null : place.name, Locale.getDefault());
        }, maxLines);
    }

    static DesignWidget quote(WidgetNode node, Style style, DesignContext ctx) {
        String text = style.prop("text", "Your quote goes here.");
        String attribution = style.prop("attribution", "").trim();
        TextBlockView view = new TextBlockView(ctx.android(), style.align, style.valign);
        java.util.ArrayList<TextBlockView.Run> runs = new java.util.ArrayList<>();
        runs.add(new TextBlockView.Run(style.font.apply(text), Ink.paint(style.font, style.color),
                style.font.lineHeight, 0, 0));
        if (!attribution.isEmpty()) {
            String credit = style.font2.apply("— " + attribution);
            runs.add(new TextBlockView.Run(credit, Ink.paint(style.font2, style.muted), style.font2.lineHeight,
                    2, Math.max(style.font.sizePx * 0.55f, style.font2.sizePx)));
        }
        view.setRuns(runs);
        return () -> view;
    }

    interface Source {
        String text();
    }

    /** One run of text in {@code font}/{@code color}, refreshed each minute when it can change. */
    static final class Line extends TickingWidget {
        private final TextBlockView view;
        private final TickingWidget.Rate refresh;
        private final Source source;
        private final int maxLines;

        Line(DesignContext ctx, Style style, TickingWidget.Rate refresh, Source source, int maxLines) {
            super(ctx, style);
            this.refresh = refresh;
            this.source = source;
            this.maxLines = maxLines;
            view = new TextBlockView(ctx.android(), style.align, style.valign);
            tick();
        }

        @Override
        public View view() {
            return view;
        }

        @Override
        protected TickingWidget.Rate rate() {
            return refresh;
        }

        @Override
        protected void tick() {
            String text = style.font.apply(source.text());
            List<TextBlockView.Run> runs = Collections.singletonList(new TextBlockView.Run(text,
                    Ink.paint(style.font, style.color), style.font.lineHeight, maxLines, 0));
            view.setRuns(runs);
        }
    }
}
