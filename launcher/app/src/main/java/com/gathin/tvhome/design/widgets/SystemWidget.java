package com.gathin.tvhome.design.widgets;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.PorterDuff;
import android.graphics.PorterDuffColorFilter;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.drawable.Drawable;
import android.text.TextPaint;
import android.view.View;
import android.view.ViewParent;

import com.gathin.tvhome.R;
import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DesignWidget;
import com.gathin.tvhome.design.Style;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;

/**
 * {@code system}: Inputs, network and Settings actions as rounded {@code pill}s (icon + label),
 * plain {@code text} labels separated by middle dots, or circular {@code icon} buttons.
 */
final class SystemWidget extends TickingWidget {
    static DesignWidget create(WidgetNode node, Style style, DesignContext ctx) {
        return new SystemWidget(style, ctx);
    }

    private final String look;
    private final Row row;
    private final List<Item> actions = new ArrayList<>();

    private SystemWidget(Style style, DesignContext ctx) {
        super(ctx, style);
        String l = style.prop("style", "pill");
        look = l.equals("text") || l.equals("icon") ? l : "pill";
        row = new Row(ctx.android());
        List<String> wanted = style.props("items");
        if (wanted.isEmpty()) wanted = Collections.unmodifiableList(
                Arrays.asList("inputs", "network", "settings"));
        for (String id : wanted) {
            int icon = switch (id) {
                case "inputs" -> R.drawable.ic_input;
                case "network" -> R.drawable.ic_wifi;
                case "settings" -> R.drawable.ic_settings;
                case "search" -> R.drawable.ic_search;
                default -> 0;
            };
            if (icon == 0) continue;
            Item item = new Item(ctx.android(), id, icon);
            actions.add(item);
            row.addView(item);
        }
        tick();
        if (!ctx.screensaver()) for (Item item : actions) ctx.attachFocus(item, style.color, row.fillColor());
    }

    @Override
    public View view() {
        return row;
    }

    @Override
    protected Rate rate() {
        return Rate.MINUTE;
    }

    @Override
    protected void tick() {
        for (Item item : actions) {
            String label = switch (item.id) {
                case "inputs" -> "Inputs";
                case "network" -> {
                    String n = ctx.networkLabel();
                    yield n == null || n.isBlank() ? "Network" : n;
                }
                case "search" -> "Search";
                default -> "Settings";
            };
            item.setLabel(label);
        }
        row.requestLayout();
    }

    @Override
    public List<View> focusables() {
        return ctx.screensaver() ? Collections.emptyList() : row.focusables();
    }

    @Override
    public boolean focusEntering(float screenX, float screenY) {
        return !ctx.screensaver() && row.focusEntering(screenX, screenY);
    }

    /** Lays the actions out in one row and draws the text style's separators. */
    final class Row extends FocusGrid {
        private final Paint dot = Ink.fill(style.muted);
        private float itemH, gap;

        Row(Context c) {
            super(c);
            setWillNotDraw(false);
        }

        int fillColor() {
            return switch (look) {
                case "pill" -> style.background != 0
                        ? Colors.lift(style.background | 0xFF000000, 0.07f) : Colors.withAlpha(style.color, 0x1F);
                case "icon" -> Colors.withAlpha(style.color, style.background != 0 ? 0x12 : 0x1A);
                default -> 0;
            };
        }

        @Override
        protected int columns() {
            return Math.max(1, actions.size());
        }

        @Override
        protected void onMeasure(int w, int h) {
            setMeasuredDimension(MeasureSpec.getSize(w), MeasureSpec.getSize(h));
        }

        @Override
        protected void onLayout(boolean changed, int l, int t, int r, int b) {
            float W = r - l, H = b - t;
            this.items.clear();
            int n = actions.size();
            if (n == 0 || W <= 0 || H <= 0) return;
            float size = style.font.sizePx;
            boolean tray = style.background != 0;
            float[] widths = new float[n];
            float x, y;
            switch (look) {
                case "icon" -> {
                    itemH = Math.min(H * (tray ? 0.8f : 1f), Math.max(size * 3f, H * 0.6f));
                    gap = itemH * 0.35f;
                    for (int i = 0; i < n; i++) widths[i] = itemH;
                }
                case "text" -> {
                    itemH = Math.min(H, Math.max(size * 2.4f, H * 0.7f));
                    gap = size * 1.6f;
                    for (int i = 0; i < n; i++) widths[i] = actions.get(i).naturalWidth();
                }
                default -> {
                    itemH = Math.min(H * (tray ? 0.7f : 1f), size * 3.1f);
                    gap = itemH * 0.28f;
                    for (int i = 0; i < n; i++) widths[i] = actions.get(i).naturalWidth();
                }
            }
            float total = gap * (n - 1);
            for (float w : widths) total += w;
            if (total > W) {
                // Too wide: tighten the gaps first, then shrink the actions evenly.
                gap = Math.max(size * 0.4f, gap - (total - W) / Math.max(1, n - 1));
                total = gap * (n - 1);
                for (float w : widths) total += w;
                if (total > W) {
                    float k = (W - gap * (n - 1)) / (total - gap * (n - 1));
                    for (int i = 0; i < n; i++) widths[i] *= k;
                    total = W;
                }
            }
            y = (H - itemH) / 2f;
            if (tray && !look.equals("text")) {
                // Inside a panel: distribute evenly, outer margins equal to the gaps.
                float inner = W - (total - gap * (n - 1));
                float even = inner / (n + 1);
                if (look.equals("pill")) {
                    float margin = (H - itemH) / 2f;
                    float share = (W - 2 * margin - gap * (n - 1)) / n;
                    x = margin;
                    for (int i = 0; i < n; i++) {
                        place(actions.get(i), x, y, share, itemH);
                        x += share + gap;
                    }
                    return;
                }
                x = even;
                for (int i = 0; i < n; i++) {
                    place(actions.get(i), x, y, widths[i], itemH);
                    x += widths[i] + even;
                }
                return;
            }
            x = Ink.alignX(style.align, 0, W, total);
            for (int i = 0; i < n; i++) {
                place(actions.get(i), x, y, widths[i], itemH);
                x += widths[i] + gap;
            }
        }

        private void place(Item v, float x, float y, float w, float h) {
            int l = Math.round(x), t = Math.round(y), r = Math.round(x + w), b = Math.round(y + h);
            v.measure(MeasureSpec.makeMeasureSpec(r - l, MeasureSpec.EXACTLY),
                    MeasureSpec.makeMeasureSpec(b - t, MeasureSpec.EXACTLY));
            v.layout(l, t, r, b);
            v.setPivotX((r - l) / 2f);
            v.setPivotY((b - t) / 2f);
            this.items.add(v);
        }

        @Override
        protected void onDraw(Canvas canvas) {
            if (!look.equals("text") || this.items.size() < 2) return;
            float r = Math.max(1.5f, style.font.sizePx * 0.09f);
            for (int i = 0; i < this.items.size() - 1; i++) {
                View a = this.items.get(i), b = this.items.get(i + 1);
                float cx = (a.getRight() + b.getLeft()) / 2f;
                float cy = a.getTop() + a.getHeight() / 2f;
                canvas.drawCircle(cx, cy, r, dot);
            }
        }
    }

    /** One action: pill, text label or round icon button. */
    final class Item extends View implements com.gathin.tvhome.design.FocusShape {
        /** Focus rings follow the drawn circle or pill, not the square view. */
        @Override
        public float focusShape(RectF out) {
            float w = getWidth(), h = getHeight();
            if (look.equals("icon")) {
                float d = Math.min(w, h);
                out.set((w - d) / 2f, (h - d) / 2f, (w + d) / 2f, (h + d) / 2f);
                return d / 2f;
            }
            if (look.equals("pill")) {
                out.set(0, 0, w, h);
                return style.radius > 0 ? Math.min(style.radius, h / 2f) : h / 2f;
            }
            return -1f;
        }

        final String id;
        private final Drawable icon;
        private final TextPaint label;
        private final Paint fill = Ink.fill(0);
        private final RectF rect = new RectF();
        private String text = "";
        private String fitted = "";
        private int fittedW = -1;
        private float invert;
        private int tint;

        Item(Context c, String id, int iconRes) {
            super(c);
            this.id = id;
            Drawable d = c.getDrawable(iconRes);
            icon = d == null ? null : d.mutate();
            label = Ink.paint(style.font, style.color);
            boolean interactive = !ctx.screensaver();
            setFocusable(interactive);
            setClickable(interactive);
            if (interactive) setOnClickListener(v -> ctx.openSystem(id));
        }

        void setLabel(String value) {
            String next = style.font.apply(value);
            if (next.equals(text)) return;
            text = next;
            fittedW = -1;
            setContentDescription(value);
            invalidate();
        }

        float naturalWidth() {
            TextPaint measure = new TextPaint(label);
            measure.setTextSize(style.font.sizePx);
            float size = style.font.sizePx;
            float tw = Ink.width(measure, text);
            if (look.equals("text")) return tw + size * 0.6f;
            float h = Math.min(size * 3.1f, Math.max(1, getHeight() > 0 ? getHeight() : size * 3.1f));
            return h * 0.42f + size * 0.6f + tw + h * 0.9f;
        }

        public void setInvert(float t) {
            invert = Math.max(0f, Math.min(1f, t));
            invalidate();
        }

        public float getInvert() {
            return invert;
        }

        @Override
        protected void onFocusChanged(boolean gain, int direction, Rect previous) {
            super.onFocusChanged(gain, direction, previous);
            ViewParent p = getParent();
            if (gain && p instanceof FocusGrid grid) grid.onItemFocused(this);
            invalidate();
        }

        @Override
        protected void onDraw(Canvas canvas) {
            float w = getWidth(), h = getHeight();
            if (w <= 0 || h <= 0) return;
            int base = row.fillColor();
            int ink = style.color;
            int swapped = Colors.alpha(base) > 0x80 ? base : Colors.bestInk(ink | 0xFF000000, 0xFF000000, 0xFFFFFFFF);
            int inkNow = Colors.mix(ink, swapped, invert);
            int fillNow = invert <= 0 ? base : Colors.mix(base == 0 ? Colors.withAlpha(ink, 0) : base, ink | 0xFF000000, invert);
            if (Colors.alpha(fillNow) > 0) {
                fill.setColor(fillNow);
                if (look.equals("icon")) {
                    float d = Math.min(w, h);
                    canvas.drawCircle(w / 2f, h / 2f, d / 2f, fill);
                } else {
                    rect.set(0, 0, w, h);
                    float r = look.equals("pill") && style.radius > 0 ? Math.min(style.radius, h / 2f) : h / 2f;
                    canvas.drawRoundRect(rect, r, r, fill);
                }
            }
            if (icon != null && inkNow != tint) {
                tint = inkNow;
                icon.setColorFilter(new PorterDuffColorFilter(inkNow, PorterDuff.Mode.SRC_IN));
            }
            switch (look) {
                case "icon" -> {
                    if (icon == null) return;
                    int s = Math.round(Math.min(w, h) * 0.46f);
                    int l = Math.round((w - s) / 2f), t = Math.round((h - s) / 2f);
                    icon.setBounds(l, t, l + s, t + s);
                    icon.draw(canvas);
                }
                case "text" -> {
                    if (fittedW != (int) w) {
                        label.setTextSize(style.font.sizePx);
                        fitted = Ink.fitLine(label, text, w, 0.8f);
                        fittedW = (int) w;
                    }
                    label.setColor(inkNow);
                    float tw = Ink.width(label, fitted);
                    canvas.drawText(fitted, (w - tw) / 2f, h / 2f + Ink.capHeight(label) / 2f, label);
                }
                default -> {
                    float s = h * 0.42f;
                    float padL = h * 0.42f;
                    float gapI = style.font.sizePx * 0.6f;
                    if (fittedW != (int) w) {
                        label.setTextSize(style.font.sizePx);
                        fitted = Ink.fitLine(label, text, w - padL * 2 - s - gapI, 0.8f);
                        fittedW = (int) w;
                    }
                    float tw = Ink.width(label, fitted);
                    float content = s + gapI + tw;
                    float x = (w - content) / 2f;
                    if (icon != null) {
                        int l = Math.round(x), t = Math.round((h - s) / 2f);
                        icon.setBounds(l, t, l + Math.round(s), t + Math.round(s));
                        icon.draw(canvas);
                    }
                    label.setColor(inkNow);
                    canvas.drawText(fitted, x + s + gapI, h / 2f + Ink.capHeight(label) / 2f, label);
                }
            }
        }
    }
}
