package com.gathin.tvhome.design.widgets;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.view.View;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DesignWidget;
import com.gathin.tvhome.design.Style;

/** {@code divider} and {@code shape}. */
final class GeometryWidgets {
    private GeometryWidgets() {}

    static DesignWidget divider(WidgetNode node, Style style, DesignContext ctx) {
        boolean vertical = "vertical".equals(style.prop("orientation", "horizontal"));
        // Whole device pixels keep hairlines crisp; never thinner than one pixel.
        float thickness = Math.max(1f, Math.round(ctx.px(Math.max(0, style.prop("thickness", 2.0)))));
        View view = new RuleView(ctx.android(), vertical, thickness, style.propColor("color", style.color));
        return () -> view;
    }

    static DesignWidget shape(WidgetNode node, Style style, DesignContext ctx) {
        String kind = style.prop("kind", "circle");
        float rotation = (float) style.prop("rotation", 0.0);
        int fill = style.propColor("fill", style.accent);
        View view = new ShapeView(ctx.android(), kind, rotation, fill);
        return () -> view;
    }

    static final class RuleView extends View {
        private final boolean vertical;
        private final float thickness;
        private final Paint paint;

        RuleView(Context c, boolean vertical, float thickness, int color) {
            super(c);
            this.vertical = vertical;
            this.thickness = thickness;
            paint = new Paint();
            paint.setColor(color);
        }

        @Override
        protected void onDraw(Canvas canvas) {
            float w = getWidth(), h = getHeight();
            if (vertical) {
                float x = Math.round((w - thickness) / 2f);
                canvas.drawRect(x, 0, x + Math.min(thickness, Math.max(1f, w)), h, paint);
            } else {
                float y = Math.round((h - thickness) / 2f);
                canvas.drawRect(0, y, w, y + Math.min(thickness, Math.max(1f, h)), paint);
            }
        }
    }

    /**
     * Anti-aliased geometry filling the rect, rotated about its center. Rotated shapes may extend
     * past the rect (as in a poster); the host should not clip shape views.
     */
    static final class ShapeView extends View {
        private final String kind;
        private final float rotation;
        private final Paint fill, stroke;
        private final RectF r = new RectF();
        private final Path path = new Path();

        ShapeView(Context c, String kind, float rotation, int color) {
            super(c);
            this.kind = kind;
            this.rotation = rotation;
            fill = Ink.fill(color);
            stroke = Ink.stroke(color, 1);
            stroke.setStrokeCap(Paint.Cap.BUTT);
        }

        @Override
        protected void onDraw(Canvas canvas) {
            float w = getWidth(), h = getHeight();
            if (w <= 0 || h <= 0) return;
            canvas.save();
            canvas.rotate(rotation, w / 2f, h / 2f);
            float ring = Math.min(w, h) * 0.12f;
            switch (kind) {
                case "square" -> canvas.drawRect(0, 0, w, h, fill);
                case "semicircle" -> {
                    // Flat side down: the top half of an ellipse as wide as the rect, twice as tall.
                    r.set(0, 0, w, 2 * h);
                    canvas.drawArc(r, 180, 180, true, fill);
                }
                case "quarter" -> {
                    // Quarter disc pivoting on the bottom-left corner.
                    r.set(-w, 0, w, 2 * h);
                    canvas.drawArc(r, 270, 90, true, fill);
                }
                case "triangle" -> {
                    path.reset();
                    path.moveTo(w / 2f, 0);
                    path.lineTo(w, h);
                    path.lineTo(0, h);
                    path.close();
                    canvas.drawPath(path, fill);
                }
                case "ring" -> {
                    stroke.setStrokeWidth(ring);
                    r.set(ring / 2f, ring / 2f, w - ring / 2f, h - ring / 2f);
                    canvas.drawOval(r, stroke);
                }
                case "line" -> canvas.drawRect(0, 0, w, h, fill);
                case "arc" -> {
                    stroke.setStrokeWidth(ring);
                    r.set(ring / 2f, ring / 2f, w - ring / 2f, h - ring / 2f);
                    canvas.drawArc(r, 180, 180, false, stroke);
                }
                default -> {
                    r.set(0, 0, w, h);
                    canvas.drawOval(r, fill);
                }
            }
            canvas.restore();
        }
    }
}
