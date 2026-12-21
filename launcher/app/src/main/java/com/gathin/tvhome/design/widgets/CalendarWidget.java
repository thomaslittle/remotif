package com.gathin.tvhome.design.widgets;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.text.TextPaint;
import android.view.View;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DesignWidget;
import com.gathin.tvhome.design.Style;

import java.time.DayOfWeek;
import java.time.LocalDate;
import java.time.YearMonth;
import java.time.format.TextStyle;
import java.util.Locale;

/**
 * {@code calendar}: month name and year, weekday initials in font2, the month's days in font
 * with today on an accent disc. Days of other months are left empty.
 */
final class CalendarWidget extends TickingWidget {
    static DesignWidget create(WidgetNode node, Style style, DesignContext ctx) {
        return new CalendarWidget(style, ctx);
    }

    private final MonthView view;

    private CalendarWidget(Style style, DesignContext ctx) {
        super(ctx, style);
        view = new MonthView(ctx.android(), style, MonthGrid.startOfWeek(style.prop("startOfWeek", "monday")),
                style.prop("showWeekNumbers", false));
        tick();
    }

    @Override
    public View view() {
        return view;
    }

    @Override
    protected Rate rate() {
        return Rate.MINUTE;
    }

    @Override
    protected void tick() {
        view.setToday(LocalDate.now());
    }

    static final class MonthView extends View {
        private final Style style;
        private final DayOfWeek first;
        private final boolean weekNumbers;
        private LocalDate today;
        private YearMonth month;
        private int[][] weeks;
        private final TextPaint day, todayInk, head, year, initials, weekNo;
        private final Paint disc;
        private final String[] headers = new String[7];

        MonthView(Context c, Style style, DayOfWeek first, boolean weekNumbers) {
            super(c);
            this.style = style;
            this.first = first;
            this.weekNumbers = weekNumbers;
            day = Ink.figures(style.font, style.font.sizePx, style.color);
            day.setTextAlign(Paint.Align.CENTER);
            int ink = Colors.bestInk(style.accent | 0xFF000000, style.color, 0xFFFFFFFF, 0xFF141414);
            todayInk = Ink.figures(style.font, style.font.sizePx, ink);
            todayInk.setTextAlign(Paint.Align.CENTER);
            head = Ink.paint(style.font, style.color);
            year = Ink.figures(style.font2, style.font2.sizePx, style.muted);
            initials = Ink.paint(style.font2, style.muted);
            initials.setTextAlign(Paint.Align.CENTER);
            weekNo = Ink.figures(style.font2, style.font2.sizePx, style.muted);
            weekNo.setTextAlign(Paint.Align.CENTER);
            disc = Ink.fill(style.accent);
            DayOfWeek[] order = MonthGrid.header(first);
            for (int i = 0; i < 7; i++) {
                headers[i] = style.font2.apply(order[i].getDisplayName(TextStyle.NARROW, Locale.getDefault()));
            }
        }

        void setToday(LocalDate date) {
            if (date.equals(today)) return;
            today = date;
            month = YearMonth.from(date);
            weeks = MonthGrid.weeks(month, first);
            setContentDescription(month.getMonth().getDisplayName(TextStyle.FULL, Locale.getDefault())
                    + " " + month.getYear());
            invalidate();
        }

        @Override
        protected void onDraw(Canvas canvas) {
            float W = getWidth(), H = getHeight();
            if (W <= 0 || H <= 0 || weeks == null) return;
            int cols = 7 + (weekNumbers ? 1 : 0);
            int rows = weeks.length;
            float cellW = W / cols;
            // Header and weekday bands take a little more than a week row together.
            float unit = H / (rows + 2.1f);
            float ts = Math.min(style.font.sizePx, Math.min(unit * 0.5f, cellW * 0.42f));
            day.setTextSize(ts);
            todayInk.setTextSize(ts);
            float figure = Ink.figureHeight(day);

            // Month name in font, year in font2, sharing a baseline.
            head.setTextSize(Math.min(style.font.sizePx * 1.05f, unit * 0.6f));
            year.setTextSize(Math.max(Math.min(style.font2.sizePx, head.getTextSize() * 0.8f), head.getTextSize() * 0.55f));
            String name = style.font.apply(month.getMonth().getDisplayName(TextStyle.FULL, Locale.getDefault()));
            String yr = style.font2.apply(String.valueOf(month.getYear()));
            float nameW = Ink.width(head, name), gap = head.getTextSize() * 0.45f;
            float total = nameW + gap + Ink.width(year, yr);
            float inset = cellW * 0.5f - ts * 0.6f;   // align the header with the first column's figures
            float hx = Ink.alignX(style.align, Math.max(0, inset), W - Math.max(0, inset), total);
            float headBase = unit * 0.2f + Ink.capHeight(head);
            canvas.drawText(name, hx, headBase, head);
            canvas.drawText(yr, hx + nameW + gap, headBase, year);

            float initialsTop = unit * 1.15f;
            initials.setTextSize(Math.min(style.font2.sizePx * 1.1f, unit * 0.42f));
            weekNo.setTextSize(initials.getTextSize());
            float initialsBase = initialsTop + unit * 0.45f + Ink.capHeight(initials) / 2f;
            int c0 = weekNumbers ? 1 : 0;
            for (int i = 0; i < 7; i++) {
                canvas.drawText(headers[i], (c0 + i + 0.5f) * cellW, initialsBase, initials);
            }

            float gridTop = unit * 2.1f;
            float radius = Math.min(cellW, unit) * 0.44f;
            int todayDay = today.getDayOfMonth();
            for (int r = 0; r < rows; r++) {
                float cy = gridTop + (r + 0.5f) * unit;
                float base = cy + figure / 2f;
                if (weekNumbers) {
                    int wk = MonthGrid.weekNumber(month, weeks[r], first);
                    if (wk > 0) canvas.drawText(String.valueOf(wk), 0.5f * cellW, cy + Ink.figureHeight(weekNo) / 2f, weekNo);
                }
                for (int i = 0; i < 7; i++) {
                    int d = weeks[r][i];
                    if (d == 0) continue;
                    float cx = (c0 + i + 0.5f) * cellW;
                    if (d == todayDay) {
                        canvas.drawCircle(cx, cy, radius, disc);
                        canvas.drawText(String.valueOf(d), cx, base, todayInk);
                    } else {
                        canvas.drawText(String.valueOf(d), cx, base, day);
                    }
                }
            }
        }
    }
}
