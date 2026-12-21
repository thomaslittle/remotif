package com.gathin.tvhome.design.widgets;

import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.view.KeyEvent;
import android.view.View;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DetailLook;

import java.time.DayOfWeek;
import java.time.LocalDate;
import java.time.LocalTime;
import java.time.YearMonth;
import java.time.format.DateTimeFormatter;
import java.time.format.TextStyle;
import java.util.List;
import java.util.Locale;

/**
 * Native Today / Calendar detail: a navigable month, the selected day's agenda and upcoming
 * events from the read-only Google Calendar snapshot the desktop delivered. D-pad moves one day
 * or week, Page Up/Down moves a month, and Back belongs to the host window.
 */
public final class CalendarDetail extends View {
    private static final DateTimeFormatter DATE =
            DateTimeFormatter.ofPattern("EEEE d MMMM yyyy", Locale.getDefault());
    private static final DateTimeFormatter SHORT =
            DateTimeFormatter.ofPattern("EEE d MMM", Locale.getDefault());
    private static final DateTimeFormatter MONTH =
            DateTimeFormatter.ofPattern("MMMM yyyy", Locale.getDefault());
    private static final DateTimeFormatter UPDATED =
            DateTimeFormatter.ofPattern("HH:mm", Locale.getDefault());

    private final DesignContext ctx;
    private final DetailLook look;
    private final List<String> sections;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint line = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path shape = new Path();
    private final RectF bounds = new RectF();
    private LocalDate today = LocalDate.now();
    private LocalDate selected = today;
    private YearMonth month = YearMonth.from(selected);
    private CalendarEvents.Snapshot events;
    private boolean released;

    public CalendarDetail(DesignContext ctx, DetailLook look, WidgetNode node, List<String> sections) {
        super(ctx.android());
        this.ctx = ctx;
        this.look = look;
        this.sections = sections;
        setFocusable(true);
        setFocusableInTouchMode(true);
        line.setStyle(Paint.Style.STROKE);
        line.setStrokeCap(Paint.Cap.ROUND);
        line.setStrokeJoin(Paint.Join.ROUND);
        reload();
        ctx.onMinute(() -> {
            if (released) return;
            LocalDate now = LocalDate.now();
            if (selected.equals(today)) selected = now;
            today = now;
            reload();
            invalidate();
        });
    }

    private void reload() {
        events = CalendarEvents.read(ctx.android());
        String description = selected.format(DATE) + ", "
                + (events == null ? 0 : events.on(selected).size()) + " events";
        setContentDescription(description);
    }

    public void release() {
        released = true;
    }

    /** D-pad moves one day or week; Page Up/Down moves a month. Back belongs to the host. */
    public boolean handleKey(KeyEvent event) {
        if (event.getAction() != KeyEvent.ACTION_DOWN || event.getRepeatCount() != 0) return false;
        switch (event.getKeyCode()) {
            case KeyEvent.KEYCODE_DPAD_LEFT -> selected = selected.minusDays(1);
            case KeyEvent.KEYCODE_DPAD_RIGHT -> selected = selected.plusDays(1);
            case KeyEvent.KEYCODE_DPAD_UP -> selected = selected.minusWeeks(1);
            case KeyEvent.KEYCODE_DPAD_DOWN -> selected = selected.plusWeeks(1);
            case KeyEvent.KEYCODE_PAGE_UP -> selected = selected.minusMonths(1);
            case KeyEvent.KEYCODE_PAGE_DOWN -> selected = selected.plusMonths(1);
            default -> {
                return false;
            }
        }
        month = YearMonth.from(selected);
        setContentDescription(selected.format(DATE));
        invalidate();
        return true;
    }

    @Override
    protected void onDraw(Canvas canvas) {
        float unit = look.unit, width = getWidth(), height = getHeight();
        if (width <= 0 || height <= 0) return;
        drawHeader(canvas, width, unit);

        float top = 126 * unit;
        float gap = 30 * unit;
        float left = Math.max(330 * unit, width * 0.48f);
        float rightX = left + gap;
        float rightW = width - rightX;
        boolean monthShown = sections.isEmpty() || sections.contains("month");
        boolean agendaShown = sections.isEmpty() || sections.contains("agenda");
        boolean upcomingShown = sections.isEmpty() || sections.contains("upcoming");

        if (monthShown) drawMonth(canvas, 0, top, left - gap, height - top - 34 * unit, unit);
        if (agendaShown) drawAgenda(canvas, rightX, top, rightW, (height - top) * 0.62f, unit);
        if (upcomingShown) {
            float upcomingY = top + (height - top) * 0.64f;
            drawUpcoming(canvas, rightX, upcomingY, rightW, height - upcomingY - 34 * unit, unit);
        }
        drawFooter(canvas, width, height, unit);
    }

    private void drawHeader(Canvas canvas, float width, float unit) {
        tag(canvas, "TODAY", 0, 18 * unit, unit);
        String date = selected.format(DATE).toUpperCase(Locale.getDefault());
        text(canvas, date, look.title, look.text, fit(date, look.title, 38 * unit, width * 0.66f),
                0, 80 * unit, Paint.Align.LEFT);
        String state = stateLabel();
        int stateColor = stateError() ? look.accent : look.muted;
        text(canvas, state, look.label, stateColor, 16 * unit, width, 50 * unit, Paint.Align.RIGHT);
    }

    private String stateLabel() {
        if (events == null) return "CONNECTING";
        return switch (events.state) {
            case "connecting" -> "CONNECTING";
            case "setup_required" -> "SETUP REQUIRED";
            case "disconnected" -> "NOT CONNECTED";
            case "stale" -> "STALE";
            case "error" -> "UNAVAILABLE";
            case "empty" -> "NO EVENTS";
            default -> "READ ONLY";
        };
    }

    private boolean stateError() {
        return events != null && ("error".equals(events.state) || "stale".equals(events.state));
    }

    private void drawMonth(Canvas canvas, float x, float y, float width, float height, float unit) {
        text(canvas, month.format(MONTH).toUpperCase(Locale.getDefault()), look.label, look.muted,
                20 * unit, x, y + 8 * unit, Paint.Align.LEFT);
        text(canvas, "PAGE UP / DOWN", look.label, withAlpha(look.muted, 150), 12 * unit,
                x + width, y + 8 * unit, Paint.Align.RIGHT);

        DayOfWeek first = MonthGrid.startOfWeek("monday");
        DayOfWeek[] headers = MonthGrid.header(first);
        int[][] weeks = MonthGrid.weeks(month, first);
        float cell = Math.min((width - 8 * unit) / 7f, (height - 54 * unit) / (weeks.length + 1.2f));
        float gridX = x + (width - cell * 7) / 2f;
        float gridY = y + 34 * unit;
        for (int i = 0; i < 7; i++) {
            text(canvas, headers[i].getDisplayName(TextStyle.NARROW, Locale.getDefault()),
                    look.label, look.muted, 14 * unit, gridX + (i + 0.5f) * cell,
                    gridY + cell * 0.55f, Paint.Align.CENTER);
        }

        float radius = cell * 0.35f;
        for (int row = 0; row < weeks.length; row++) {
            for (int column = 0; column < 7; column++) {
                int day = weeks[row][column];
                if (day == 0) continue;
                LocalDate date = month.atDay(day);
                float cx = gridX + (column + 0.5f) * cell;
                float cy = gridY + cell * (row + 1.62f);
                boolean chosen = date.equals(selected), current = date.equals(today);
                if (chosen) {
                    paint.setStyle(Paint.Style.FILL);
                    paint.setColor(look.accent);
                    canvas.drawCircle(cx, cy, radius, paint);
                } else if (current) {
                    line.setColor(withAlpha(look.accent, 170));
                    line.setStrokeWidth(1.5f * unit);
                    canvas.drawCircle(cx, cy, radius, line);
                }
                int ink = chosen ? Colors.bestInk(look.accent, look.text, 0xFF101820, 0xFFF5F0E6)
                        : current ? look.accent : look.text;
                text(canvas, String.valueOf(day), look.number, ink, 18 * unit, cx, cy + 6 * unit,
                        Paint.Align.CENTER);
                if (events != null && !events.on(date).isEmpty() && !chosen) {
                    paint.setStyle(Paint.Style.FILL);
                    paint.setColor(eventColor(events.on(date).get(0)));
                    canvas.drawCircle(cx, cy + radius * 0.78f, 2.2f * unit, paint);
                }
            }
        }
    }

    private void drawAgenda(Canvas canvas, float x, float y, float width, float height, float unit) {
        heading(canvas, "AGENDA", x, y + 8 * unit, unit);
        text(canvas, selected.format(SHORT).toUpperCase(Locale.getDefault()), look.label, look.muted,
                14 * unit, x + width, y + 8 * unit, Paint.Align.RIGHT);
        if (events == null || events.state.equals("connecting")) {
            message(canvas, "Reading calendar…", x, y + 54 * unit, width, 22 * unit, look.muted);
            return;
        }
        if ("setup_required".equals(events.state)) {
            message(canvas, "Google Calendar needs setup. Open Remotif on your computer, then Settings → Connection → Google Calendar.",
                    x, y + 54 * unit, width, 21 * unit, look.muted);
            return;
        }
        if ("disconnected".equals(events.state)) {
            message(canvas, "Google Calendar is not connected. Open Remotif on your computer to connect it read-only.",
                    x, y + 54 * unit, width, 21 * unit, look.muted);
            return;
        }
        if ("error".equals(events.state)) {
            message(canvas, events.error == null || events.error.isEmpty()
                    ? "Calendar is unavailable." : events.error, x, y + 54 * unit, width, 21 * unit, look.muted);
            return;
        }
        List<CalendarEvents.Event> list = events.on(selected);
        if (list.isEmpty()) {
            message(canvas, "No events scheduled.", x, y + 54 * unit, width, 22 * unit, look.muted);
            return;
        }
        float rowY = y + 54 * unit;
        float rowHeight = 70 * unit;
        for (CalendarEvents.Event event : list) {
            float accentX = x;
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(eventColor(event));
            bounds.set(accentX, rowY - 18 * unit, accentX + 4 * unit, rowY + 34 * unit);
            canvas.drawRoundRect(bounds, 2 * unit, 2 * unit, paint);

            String when = event.allDay ? "ALL DAY"
                    : time(event.start) + (event.end == null ? "" : " – " + time(event.end));
            text(canvas, when, look.label, event.allDay ? look.accent : look.muted, 17 * unit,
                    x + 16 * unit, rowY, Paint.Align.LEFT);
            float titleX = x + 130 * unit;
            text(canvas, event.title, look.title, look.text,
                    fit(event.title, look.title, 25 * unit, width - 138 * unit),
                    titleX, rowY, Paint.Align.LEFT);
            String detail = event.location.isEmpty() ? event.calendar
                    : event.calendar + " · " + event.location;
            text(canvas, detail, look.label, look.muted,
                    fit(detail, look.label, 17 * unit, width - 138 * unit),
                    titleX, rowY + 24 * unit, Paint.Align.LEFT);
            rowY += rowHeight;
            if (rowY > y + height - 20 * unit) break;
        }
    }

    private void drawUpcoming(Canvas canvas, float x, float y, float width, float height, float unit) {
        heading(canvas, "UPCOMING", x, y + 8 * unit, unit);
        if (events == null || !events.connected() || events.events.isEmpty()) {
            message(canvas, events != null && events.connected() ? "Nothing upcoming."
                    : "Connect Google Calendar to see the days ahead.", x, y + 44 * unit, width,
                    19 * unit, look.muted);
            return;
        }
        List<CalendarEvents.Event> list = events.upcoming(selected, 4);
        if (list.isEmpty()) {
            message(canvas, "Nothing upcoming.", x, y + 44 * unit, width, 19 * unit, look.muted);
            return;
        }
        float rowY = y + 40 * unit;
        for (CalendarEvents.Event event : list) {
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(eventColor(event));
            canvas.drawCircle(x + 3 * unit, rowY - 6 * unit, 3 * unit, paint);
            text(canvas, SHORT.format(event.date).toUpperCase(Locale.getDefault()), look.label,
                    look.muted, 15 * unit, x + 14 * unit, rowY, Paint.Align.LEFT);
            text(canvas, event.title, look.body, look.text,
                    fit(event.title, look.body, 20 * unit, width - 110 * unit),
                    x + 100 * unit, rowY, Paint.Align.LEFT);
            rowY += 34 * unit;
            if (rowY > y + height - 10 * unit) break;
        }
    }

    private void drawFooter(Canvas canvas, float width, float height, float unit) {
        String message;
        int color;
        if (events == null || "connecting".equals(events.state)) {
            message = "Google Calendar · preparing";
            color = look.muted;
        } else if ("setup_required".equals(events.state)) {
            message = "Google Calendar · setup required on the Remotif desktop";
            color = look.accent;
        } else if ("disconnected".equals(events.state)) {
            message = "Google Calendar · not connected";
            color = look.accent;
        } else if (!events.connected()) {
            message = "Google Calendar · unavailable";
            color = look.accent;
        } else {
            message = "Google Calendar · read only";
            if (events.checkedAt > 0) {
                message += " · updated " + UPDATED.format(java.time.Instant.ofEpochSecond(events.checkedAt)
                        .atZone(java.time.ZoneId.systemDefault()).toLocalTime());
            }
            color = "stale".equals(events.state) ? look.accent : look.muted;
        }
        text(canvas, message, look.label, color, fit(message, look.label, 14 * unit, width),
                0, height - 2 * unit, Paint.Align.LEFT);
    }

    private int eventColor(CalendarEvents.Event event) {
        return event.color == 0 ? look.accent : event.color;
    }

    private void message(Canvas canvas, String text, float x, float y, float width, float size, int color) {
        float lineY = y;
        StringBuilder current = new StringBuilder();
        for (String word : text.split(" ")) {
            String next = current.length() == 0 ? word : current + " " + word;
            if (width(next, look.body, size) > width && current.length() > 0) {
                text(canvas, current.toString(), look.body, color, size, x, lineY, Paint.Align.LEFT);
                lineY += size * 1.4f;
                current = new StringBuilder(word);
            } else {
                current = new StringBuilder(next);
            }
        }
        if (current.length() > 0) text(canvas, current.toString(), look.body, color, size, x, lineY, Paint.Align.LEFT);
    }

    private void tag(Canvas canvas, String value, float x, float y, float unit) {
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(look.tagColor);
        float tagWidth = Math.max(72 * unit, value.length() * 11 * unit + 28 * unit);
        shape.rewind();
        shape.moveTo(x, y);
        shape.lineTo(x + tagWidth, y);
        shape.lineTo(x + tagWidth + 7 * unit, y + 26 * unit);
        shape.lineTo(x + 7 * unit, y + 26 * unit);
        shape.close();
        canvas.drawPath(shape, paint);
        text(canvas, value, look.label, look.tagInk, 16 * unit, x + 14 * unit, y + 18 * unit,
                Paint.Align.LEFT);
    }

    private void heading(Canvas canvas, String value, float x, float y, float unit) {
        paint.setStyle(Paint.Style.FILL);
        paint.setColor(withAlpha(look.accent, 210));
        canvas.drawRect(x, y - 13 * unit, x + 22 * unit, y - 7 * unit, paint);
        text(canvas, value, look.label, look.muted, 17 * unit, x + 32 * unit, y, Paint.Align.LEFT);
    }

    private String time(LocalTime value) {
        if (value == null) return "";
        boolean h24 = ClockText.is24(ctx.clockFormat());
        return ClockText.time(value, h24) + (h24 ? "" : " " + ClockText.meridiem(value, Locale.getDefault()));
    }

    private static int withAlpha(int color, int alpha) {
        return (color & 0x00FFFFFF) | (Math.max(0, Math.min(255, alpha)) << 24);
    }

    private void text(Canvas canvas, String value, DesignContext.Font font, int color, float size,
                      float x, float y, Paint.Align align) {
        paint.setStyle(Paint.Style.FILL);
        paint.setTypeface(font.typeface == null ? Typeface.DEFAULT : font.typeface);
        paint.setTextSize(size);
        paint.setLetterSpacing(font.tracking);
        paint.setColor(color);
        paint.setTextAlign(align);
        canvas.drawText(font.apply(value == null ? "" : value), x, y, paint);
    }

    private float width(String value, DesignContext.Font font, float size) {
        paint.setTypeface(font.typeface == null ? Typeface.DEFAULT : font.typeface);
        paint.setTextSize(size);
        paint.setLetterSpacing(font.tracking);
        return paint.measureText(font.apply(value == null ? "" : value));
    }

    private float fit(String value, DesignContext.Font font, float size, float max) {
        float width = width(value, font, size);
        return width <= max ? size : Math.max(size * 0.58f, size * max / Math.max(1, width));
    }
}
