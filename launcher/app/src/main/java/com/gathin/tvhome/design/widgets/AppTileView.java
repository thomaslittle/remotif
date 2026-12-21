package com.gathin.tvhome.design.widgets;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapShader;
import android.graphics.Canvas;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.drawable.Drawable;
import android.text.Layout;
import android.text.StaticLayout;
import android.text.TextPaint;
import android.text.TextUtils;
import android.view.View;
import android.view.ViewParent;

import com.gathin.tvhome.design.BackdropBlur;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.Style;
import com.gathin.tvhome.design.glass.CardGlassMath;
import com.google.gson.JsonElement;

import java.util.List;
import java.util.Locale;
import java.util.Map;

/**
 * One app tile, fully custom drawn for each {@code tileStyle}. Focusable and clickable; the host's
 * focus motion is attached by the owning widget. {@link #setInvert(float)} lets an {@code invert}
 * or {@code fill} focus effect swap the tile's own ink and fill smoothly.
 */
public final class AppTileView extends View implements com.gathin.tvhome.design.FocusShape {

    /** Shared, resolved look of every tile in one widget. */
    static final class Look {
        final String kind;
        final Style style;
        final DesignContext ctx;
        final Map<String, JsonElement> props;
        final float iconSize;
        final float radius;
        final boolean radiusExplicit;
        final List<Integer> palette;
        final boolean explicitColor;
        final String caption;
        final boolean iconFrame;
        final boolean showIndexBadge;

        final boolean legacyLabels, titleExplicit, showTitle, showIcon;
        final float titleSize, captionSize;
        final float iconOffsetX, iconOffsetY, titleOffsetX, titleOffsetY, captionOffsetX, captionOffsetY;
        final int titleMaxLines;
        final float titleLineSpacing;
        final int footerRuleInset;
        final float footerRuleThickness;
        final int footerRuleColor;
        final float footerRuleOpacity;
        final boolean sideShade;
        final float sideShadeOpacity, sideShadeExtent;
        final boolean reflection;
        final float reflectionHeight, reflectionGap, reflectionOpacity;
        final boolean rim;
        final float rimOpacity;
        final boolean watermark;
        final float watermarkOpacity, watermarkAngle, watermarkSize, watermarkX, watermarkY;
        final boolean hexOrnament;
        final float hexOpacity, hexSize;
        final int hexColor;
        final boolean art;
        final float artHeight, artOpacity, artDissolve;
        final boolean titleShadow;
        final float titleShadowOpacity;
        final float bodyOpacity;
        final float backdropBlur;

        /** Row fill for {@code row}; translucent plate for {@code circle}. */
        final int rowFill, plate, plateEdge;

        Look(String kind, Style style, DesignContext ctx, float iconSize, List<Integer> palette,
                boolean explicitColor, boolean radiusExplicit, Map<String, JsonElement> props) {
            this.kind = kind;
            this.style = style;
            this.ctx = ctx;
            this.props = props;
            this.iconSize = iconSize;
            this.palette = palette;
            this.explicitColor = explicitColor;
            this.radiusExplicit = radiusExplicit;
            this.caption = str(props, "tileCaption", "");
            this.iconFrame = bool(props, "iconFrame", false);
            this.showIndexBadge = showIndexBadge(raw(props, "showIndexBadge"));
            this.legacyLabels = bool(props, "showLabels", false);
            this.titleExplicit = raw(props, "showTitle") != null && !raw(props, "showTitle").isJsonNull();
            this.showTitle = bool(props, "showTitle", true);
            this.showIcon = bool(props, "showIcon", true);
            this.titleSize = (float) clamp(num(props, "titleSize", 0), 0, 300);
            this.captionSize = (float) clamp(num(props, "captionSize", 0), 0, 200);
            this.iconOffsetX = (float) clamp(num(props, "iconOffsetX", 0), -100, 100);
            this.iconOffsetY = (float) clamp(num(props, "iconOffsetY", 0), -100, 100);
            this.titleOffsetX = (float) clamp(num(props, "titleOffsetX", 0), -200, 200);
            this.titleOffsetY = (float) clamp(num(props, "titleOffsetY", 0), -200, 200);
            this.captionOffsetX = (float) clamp(num(props, "captionOffsetX", 0), -200, 200);
            this.captionOffsetY = (float) clamp(num(props, "captionOffsetY", 0), -200, 200);
            this.titleMaxLines = (int) Math.round(clamp(num(props, "titleMaxLines", 0), 0, 4));
            this.titleLineSpacing = (float) clamp(num(props, "titleLineSpacing", -1), -1, 2);
            this.footerRuleInset = footerRuleInset(raw(props, "footerRuleInset"));
            this.footerRuleThickness = (float) clamp(num(props, "footerRuleThickness", 1.5), 0, 12);
            this.footerRuleOpacity = (float) clamp(num(props, "footerRuleOpacity", 58.0 / 255.0), 0, 1);
            this.footerRuleColor = color(ctx, props, "footerRuleColor", style.color);
            this.sideShade = sideShade(raw(props, "sideShade"));
            this.sideShadeOpacity = sideShadeOpacity(raw(props, "sideShadeOpacity"));
            this.sideShadeExtent = sideShadeExtent(raw(props, "sideShadeExtent"));
            this.reflection = bool(props, "reflection", true);
            this.reflectionHeight = (float) clamp(num(props, "reflectionHeight", -1), -1, 0.5);
            this.reflectionGap = (float) clamp(num(props, "reflectionGap", -1), -1, 100);
            this.reflectionOpacity = (float) clamp(num(props, "reflectionOpacity", 1), 0, 1);
            this.rim = bool(props, "rim", true);
            this.rimOpacity = (float) clamp(num(props, "rimOpacity", 1), 0, 1);
            this.watermark = bool(props, "watermark", true);
            this.watermarkOpacity = (float) clamp(num(props, "watermarkOpacity", 1), 0, 1);
            this.watermarkAngle = (float) clamp(num(props, "watermarkAngle", -14), -180, 180);
            this.watermarkSize = (float) clamp(num(props, "watermarkSize", 0.34), 0.05, 1);
            this.watermarkX = (float) clamp(num(props, "watermarkX", 0.12), -0.5, 1.5);
            this.watermarkY = (float) clamp(num(props, "watermarkY", 0.72), -0.5, 1.5);
            this.hexOrnament = bool(props, "hexOrnament", true);
            this.hexOpacity = (float) clamp(num(props, "hexOpacity", 1), 0, 1);
            this.hexSize = (float) clamp(num(props, "hexSize", 0.085), 0.02, 0.3);
            this.hexColor = color(ctx, props, "hexColor", style.color);
            this.art = bool(props, "art", true);
            this.artHeight = (float) clamp(num(props, "artHeight", 0.6), 0, 1);
            this.artOpacity = (float) clamp(num(props, "artOpacity", 1), 0, 1);
            this.artDissolve = (float) clamp(num(props, "artDissolve", 1), 0, 1);
            this.titleShadow = bool(props, "titleShadow", true);
            this.titleShadowOpacity = (float) clamp(num(props, "titleShadowOpacity", 1), 0, 1);
            this.bodyOpacity = CardGlassMath.bodyOpacity(num(props, "bodyOpacity", 1));
            this.backdropBlur = CardGlassMath.blur(num(props, "backdropBlur", 0));
            radius = radiusExplicit ? style.radius : ctx.px(kind.equals("swatch") ? 0 : 14);
            rowFill = style.background != 0
                    ? Colors.mix(style.background | 0xFF000000, style.color | 0xFF000000, 0.045f)
                    : Colors.withAlpha(style.color, 0x14);
            plate = Colors.withAlpha(style.color, 0x1C);
            plateEdge = Colors.withAlpha(style.color, 0x30);
        }

        /** Keep RGB and scale only the body alpha; labels, icons and art stay opaque. */
        int bodyFill(int color) {
            return CardGlassMath.bodyColor(color, bodyOpacity);
        }

        private static JsonElement raw(Map<String, JsonElement> props, String name) {
            return props == null ? null : props.get(name);
        }

        private static boolean bool(Map<String, JsonElement> props, String name, boolean fallback) {
            JsonElement value = raw(props, name);
            return value != null && value.isJsonPrimitive() && value.getAsJsonPrimitive().isBoolean()
                    ? value.getAsBoolean() : fallback;
        }

        private static double num(Map<String, JsonElement> props, String name, double fallback) {
            JsonElement value = raw(props, name);
            return value != null && value.isJsonPrimitive() && value.getAsJsonPrimitive().isNumber()
                    ? value.getAsDouble() : fallback;
        }

        private static String str(Map<String, JsonElement> props, String name, String fallback) {
            JsonElement value = raw(props, name);
            return value != null && value.isJsonPrimitive() && value.getAsJsonPrimitive().isString()
                    ? value.getAsString() : fallback;
        }

        private static int color(DesignContext ctx, Map<String, JsonElement> props, String name, int fallback) {
            String token = str(props, name, "");
            return token.isEmpty() ? fallback : ctx.color(token, fallback);
        }

        private static float clamp(float value, float min, float max) {
            return Math.max(min, Math.min(max, value));
        }

        private static double clamp(double value, double min, double max) {
            return Math.max(min, Math.min(max, value));
        }

        /**
         * {@code props.showIndexBadge}, default true. Any non-boolean keeps the decorative badge
         * visible; it never changes the app, caption, icon, geometry or focus.
         */
        static boolean showIndexBadge(JsonElement value) {
            return value == null || !value.isJsonPrimitive() || !value.getAsJsonPrimitive().isBoolean()
                    || value.getAsBoolean();
        }

        /** Only the {@code shard} card carries the accent index badge; other styles are untouched. */
        static boolean drawsIndexBadge(String kind, boolean showIndexBadge) {
            return showIndexBadge && "shard".equals(kind);
        }

        /**
         * {@code props.footerRuleInset}, default -1 (auto). Auto reserves the badge width only when
         * the badge is drawn; otherwise the footer rule reaches the card's right edge. An explicit
         * right inset is 0..200 canvas pixels from that same endpoint. Anything else is auto.
         */
        static int footerRuleInset(JsonElement value) {
            if (value == null || !value.isJsonPrimitive() || !value.getAsJsonPrimitive().isNumber()) return -1;
            int px = (int) Math.round(value.getAsDouble());
            if (px < 0) return -1;
            return Math.min(200, px);
        }

        /** {@code props.sideShade}, default true. Any non-boolean keeps the shading visible. */
        static boolean sideShade(JsonElement value) {
            return value == null || !value.isJsonPrimitive() || !value.getAsJsonPrimitive().isBoolean()
                    || value.getAsBoolean();
        }

        /** {@code props.sideShadeOpacity}, default 1, clamped to 0..1. */
        static float sideShadeOpacity(JsonElement value) {
            if (value == null || !value.isJsonPrimitive() || !value.getAsJsonPrimitive().isNumber()) return 1f;
            return clamp((float) value.getAsDouble(), 0f, 1f);
        }

        /** {@code props.sideShadeExtent}, default 1, clamped to 0.2..1. */
        static float sideShadeExtent(JsonElement value) {
            if (value == null || !value.isJsonPrimitive() || !value.getAsJsonPrimitive().isNumber()) return 1f;
            return clamp((float) value.getAsDouble(), 0.2f, 1f);
        }

        /**
         * Right end of the shard card's footer rule. Auto (-1) reserves the badge width only when the
         * badge is drawn and otherwise reaches the card's right edge; an explicit inset is measured
         * from that same endpoint.
         */
        static float footerRuleEnd(float w, float ch, float slant, boolean badgeDrawn, int inset) {
            float end = w - slant * 0.3f;
            if (inset < 0) return badgeDrawn ? end - ch * 0.26f : end;
            return end - inset;
        }

        /** Draw edge of the side shade: `extent` of the card width, always inside the card. */
        static float sideShadeEdge(float w, float extent) {
            return w * clamp(extent, 0.2f, 1f);
        }

        /** Peak alpha at the card edge; the gradient always reaches transparent at its draw edge. */
        static final int SIDE_SHADE_PEAK_ALPHA = 0x90;
        static int sideShadeStartAlpha(float opacity) {
            return Math.round(SIDE_SHADE_PEAK_ALPHA * clamp(opacity, 0f, 1f));
        }

        /** A transparent endpoint is intentional: the shade must never cut off at its draw edge. */
        static final int SIDE_SHADE_END_ALPHA = 0;

        /**
         * Identity of everything the composed shard bitmap depends on, so a decoration prop change
         * rebuilds that bitmap without clearing any other tile's cache.
         */
        private static final String[] SIGNATURE_PROPS = {
                "tileCaption", "iconFrame", "showIndexBadge", "showLabels", "showTitle", "showIcon",
                "titleSize", "captionSize", "iconOffsetX", "iconOffsetY", "titleOffsetX", "titleOffsetY",
                "captionOffsetX", "captionOffsetY", "titleMaxLines", "titleLineSpacing",
                "footerRuleInset", "footerRuleThickness", "footerRuleColor", "footerRuleOpacity",
                "sideShade", "sideShadeOpacity", "sideShadeExtent",
                "reflection", "reflectionHeight", "reflectionGap", "reflectionOpacity",
                "rim", "rimOpacity", "watermark", "watermarkOpacity", "watermarkAngle", "watermarkSize",
                "watermarkX", "watermarkY", "hexOrnament", "hexOpacity", "hexSize", "hexColor",
                "art", "artHeight", "artOpacity", "artDissolve", "titleShadow", "titleShadowOpacity",
        };

        static String signature(String kind, int index, int appColor, float iconSize,
                boolean radiusExplicit, Map<String, JsonElement> props) {
            StringBuilder out = new StringBuilder(320);
            out.append(kind).append('|').append(index).append('|').append(Integer.toHexString(appColor))
                    .append('|').append(iconSize).append('|').append(radiusExplicit);
            for (String name : SIGNATURE_PROPS) {
                JsonElement value = raw(props, name);
                out.append('|').append(name).append('=').append(value == null ? "" : value);
            }
            return out.toString();
        }

        /** Band labels under framed/icon tiles; legacy {@code showLabels} unless showTitle is explicit. */
        boolean bandLabels() {
            return titleExplicit ? showTitle : legacyLabels;
        }

        /**
         * Whether a title is drawn. When {@code showTitle} is absent, preserve the historical
         * per-style behaviour (including the legacy {@code showLabels} switch); once explicitly set,
         * it is the single title visibility control for every style.
         */
        boolean titleVisible(String tileKind, boolean hasArt) {
            if (titleExplicit) return showTitle;
            return switch (tileKind) {
                case "icon", "circle" -> legacyLabels;
                case "banner", "poster" -> legacyLabels || !hasArt;
                default -> true;
            };
        }

        float titleSizePx(float fallback) {
            return titleSize > 0 ? ctx.px(titleSize) : fallback;
        }

        float captionSizePx(float fallback) {
            return captionSize > 0 ? ctx.px(captionSize) : fallback;
        }

        /** Height of the label band under framed tiles (0 without labels). */
        float labelBand() {
            if (!bandLabels()) return 0;
            return style.font.sizePx * 1.25f + style.font.sizePx * 0.55f;
        }

        /** Natural tile width for a given cell height (fit-to-row layouts). */
        float naturalWidth(float cellH) {
            float band = labelBand();
            return switch (kind) {
                case "banner" -> Math.max(1, cellH - band) * 16f / 9f;
                case "poster" -> Math.max(1, cellH - band) * 2f / 3f;
                case "icon", "circle" -> Math.max(iconSize * 1.55f, style.font.sizePx * 6f);
                case "swatch" -> cellH;
                case "shard" -> cellH * 0.8f;
                case "index" -> style.font.sizePx * 9f;
                case "text" -> style.font.sizePx * 6f;
                default -> cellH * 6f;
            };
        }

        /** Natural tile height for a given cell width. */
        float naturalHeight(float cellW) {
            float band = labelBand();
            return switch (kind) {
                case "banner" -> cellW * 9f / 16f + band;
                case "poster" -> cellW * 1.5f + band;
                case "icon", "circle" -> iconSize + band + iconSize * 0.12f;
                case "swatch" -> cellW;
                case "shard" -> cellW * 1.25f;
                case "index" -> style.font.sizePx * 1.9f;
                case "text" -> style.font.sizePx * style.font.lineHeight * 2.2f;
                default -> style.font.sizePx * 2.2f;
            };
        }

        int swatch(int index, DesignContext.App app) {
            if (!palette.isEmpty()) return palette.get(index % palette.size()) | 0xFF000000;
            return app.color | 0xFF000000;
        }

        int bullet(int index) {
            if (!palette.isEmpty()) return palette.get(index % palette.size()) | 0xFF000000;
            return style.accent | 0xFF000000;
        }
    }

    private final Look look;
    private final DesignContext.App app;
    private final int index;
    private final Drawable icon, banner;

    private final TextPaint label, second, number;
    private final Paint fill = Ink.fill(0), plateEdge;
    private final Path blurPath = new Path();
    private MenuHost menuHost;
    private boolean moving;

    /** Native app-card menu/move owner; implemented by the containing app widget. */
    interface MenuHost {
        void openMenu(AppTileView tile, int index);
        void move(int direction);
        void commitMove();
        void cancelMove();
    }
    private final RectF frame = new RectF();
    private final Rect bounds = new Rect();
    private Bitmap art;
    private Paint artPaint;
    private String artSignature;
    private float invert;
    private String fittedLabel;
    private StaticLayout swatchLayout;
    private int laidW = -1, laidH = -1;

    AppTileView(Context c, Look look, DesignContext.App app, int index) {
        super(c);
        this.look = look;
        this.app = app;
        this.index = index;
        icon = copy(app.icon);
        banner = copy(app.banner);
        Style s = look.style;
        label = Ink.paint(s.font, s.color);
        second = Ink.paint(s.font2, s.muted);
        number = Ink.figures(s.font2, Math.max(s.font2.sizePx, s.font.sizePx * 0.62f), s.accent);
        plateEdge = Ink.stroke(look.plateEdge, Math.max(1f, look.ctx.px(1)));
        boolean interactive = !look.ctx.screensaver();
        setFocusable(interactive);
        setClickable(interactive);
        setContentDescription(app.label);
        setLongClickable(true);
        setOnLongClickListener(view -> {
            if (menuHost == null) return false;
            menuHost.openMenu(this, index);
            return true;
        });
        if (interactive) setOnClickListener(v -> look.ctx.launch(app));
    }

    private Drawable copy(Drawable d) {
        if (d == null) return null;
        Drawable.ConstantState state = d.getConstantState();
        return state != null ? state.newDrawable(getResources()).mutate() : d;
    }

    DesignContext.App app() {
        return app;
    }

    /** Normal ink of the tile (text/label color) for the host's focus effect. */
    int ink() {
        return switch (look.kind) {
            case "swatch" -> swatchInk();
            default -> look.style.color;
        };
    }

    /** Normal fill of the tile, 0 when it has none. */
    int tileFill() {
        return switch (look.kind) {
            case "row" -> look.rowFill;
            case "swatch", "shard" -> look.swatch(index, app);
            case "circle" -> look.plate;
            default -> 0;
        };
    }

    /**
     * 0 = normal, 1 = ink and fill swapped. For the host's {@code invert}/{@code fill} focus
     * motion; animate it with an ObjectAnimator on "invert".
     */
    public void setInvert(float t) {
        t = Math.max(0f, Math.min(1f, t));
        if (t == invert) return;
        invert = t;
        invalidate();
    }

    public float getInvert() {
        return invert;
    }

    private int inkNow() {
        int ink = ink(), f = tileFill();
        int swapped = Colors.alpha(f) > 0x80 ? f : Colors.bestInk(ink | 0xFF000000, 0xFF000000, 0xFFFFFFFF);
        return Colors.mix(ink, swapped, invert);
    }

    private int fillNow() {
        int f = tileFill();
        return invert <= 0 ? f : Colors.mix(f == 0 ? Colors.withAlpha(ink(), 0) : f, ink() | 0xFF000000, invert);
    }

    private int swatchInk() {
        int bg = look.swatch(index, app);
        if (look.explicitColor && Colors.contrast(bg, look.style.color) >= 3.0) return look.style.color;
        return Colors.bestInk(bg, 0xFF16140F, 0xFFF4EEE2);
    }

    @Override
    protected void onFocusChanged(boolean gainFocus, int direction, Rect previouslyFocusedRect) {
        super.onFocusChanged(gainFocus, direction, previouslyFocusedRect);
        if (gainFocus) {
            ViewParent p = getParent();
            if (p instanceof FocusGrid grid) grid.onItemFocused(this);
        }
        invalidate();
    }

    @Override
    protected void onSizeChanged(int w, int h, int oldw, int oldh) {
        laidW = -1;
    }

    String packageName() {
        return app.packageName;
    }

    void setMenuHost(MenuHost host) {
        menuHost = host;
    }

    void setMoving(boolean value) {
        moving = value;
        invalidate();
    }

    @Override
    public boolean onKeyDown(int keyCode, android.view.KeyEvent event) {
        if (moving && menuHost != null) {
            switch (keyCode) {
                case android.view.KeyEvent.KEYCODE_DPAD_LEFT:
                case android.view.KeyEvent.KEYCODE_DPAD_UP:
                    menuHost.move(-1);
                    return true;
                case android.view.KeyEvent.KEYCODE_DPAD_RIGHT:
                case android.view.KeyEvent.KEYCODE_DPAD_DOWN:
                    menuHost.move(1);
                    return true;
                case android.view.KeyEvent.KEYCODE_DPAD_CENTER:
                case android.view.KeyEvent.KEYCODE_ENTER:
                    menuHost.commitMove();
                    return true;
                case android.view.KeyEvent.KEYCODE_BACK:
                    menuHost.cancelMove();
                    return true;
                default:
                    return true;
            }
        }
        return super.onKeyDown(keyCode, event);
    }

    @Override
    public boolean onKeyUp(int keyCode, android.view.KeyEvent event) {
        if (moving) return true;
        return super.onKeyUp(keyCode, event);
    }

    @Override
    protected void onDraw(Canvas canvas) {
        int w = getWidth(), h = getHeight();
        if (w <= 0 || h <= 0) return;
        boolean relayout = w != laidW || h != laidH;
        laidW = w;
        laidH = h;
        drawBackdrop(canvas, w, h);
        switch (look.kind) {
            case "text" -> drawText(canvas, w, h, relayout);
            case "index" -> drawIndex(canvas, w, h, relayout);
            case "row" -> drawRow(canvas, w, h, relayout);
            case "swatch" -> drawSwatch(canvas, w, h, relayout);
            case "icon" -> drawIcon(canvas, w, h, relayout, false);
            case "circle" -> drawIcon(canvas, w, h, relayout, true);
            case "poster" -> drawFramed(canvas, w, h, relayout, 2f / 3f);
            case "shard" -> drawShard(canvas, w, h);
            default -> drawFramed(canvas, w, h, relayout, 16f / 9f);
        }
        if (moving) {
            fill.setStyle(Paint.Style.STROKE);
            fill.setStrokeWidth(Math.max(2, look.ctx.px(3)));
            fill.setColor(look.style.accent);
            frame.set(1, 1, w - 1, h - 1);
            canvas.drawRoundRect(frame, look.radius, look.radius, fill);
            fill.setStyle(Paint.Style.FILL);
        }
    }

    /** Where focus scale pivots vertically: a shard grows from the floor it stands on. */
    float pivotY(float h) {
        return look.kind.equals("shard") ? h * SHARD_CARD : h / 2f;
    }

    private String name() {
        return look.style.font.apply(app.label);
    }

    /** Shared blurred backdrop under the translucent body; never under the labels/icons. */
    private void drawBackdrop(Canvas canvas, int w, int h) {
        BackdropBlur blur = look.ctx.backdropBlur();
        if (blur == null || look.backdropBlur <= 0 || look.bodyOpacity >= 1) return;
        blurPath.rewind();
        if (look.kind.equals("shard")) {
            float ch = h * SHARD_CARD, slant = shardSlant(w, ch);
            blurPath.moveTo(0, 0);
            blurPath.lineTo(w - slant, 0);
            blurPath.lineTo(w, ch);
            blurPath.lineTo(slant, ch);
            blurPath.close();
        } else {
            blurPath.addRoundRect(0, 0, w, h, look.radius, look.radius, Path.Direction.CW);
        }
        blur.draw(canvas, this, blurPath, look.backdropBlur);
    }

    private void drawFillRect(Canvas canvas, int w, int h) {
        int f = fillNow();
        if (Colors.alpha(f) == 0) return;
        fill.setColor(f);
        frame.set(0, 0, w, h);
        canvas.drawRoundRect(frame, look.radius, look.radius, fill);
    }

    // ---- text --------------------------------------------------------------------------------

    private void drawText(Canvas canvas, int w, int h, boolean relayout) {
        drawFillRect(canvas, w, h);
        float size = look.titleSizePx(look.style.font.sizePx);
        if (relayout) {
            label.setTextSize(size);
            fittedLabel = Ink.fitLine(label, name(), w - size * 0.4f, 0.8f);
        }
        if (!look.titleVisible("text", false)) return;
        label.setColor(inkNow());
        float tw = Ink.width(label, fittedLabel);
        canvas.drawText(fittedLabel, (w - tw) / 2f + look.ctx.px(look.titleOffsetX),
                h / 2f + Ink.capHeight(label) / 2f + look.ctx.px(look.titleOffsetY), label);
    }

    /** Natural width of a text tile: its label plus side room for focus effects. */
    float textWidth() {
        TextPaint p = new TextPaint(label);
        float size = look.titleSizePx(look.style.font.sizePx);
        p.setTextSize(size);
        return Ink.width(p, name()) + size * 1.2f;
    }

    // ---- index: Label ··········· 1 -----------------------------------------------------------

    private void drawIndex(Canvas canvas, int w, int h, boolean relayout) {
        drawFillRect(canvas, w, h);
        float size = look.titleSizePx(look.style.font.sizePx);
        String num = String.valueOf(index + 1);
        float numW = Ink.width(number, num);
        float pad = invert > 0 ? size * 0.3f : 0;
        boolean title = look.titleVisible("index", false);
        if (relayout) {
            label.setTextSize(size);
            fittedLabel = Ink.fitLine(label, name(), w - numW - size * 1.6f, 0.85f);
        }
        float base = h / 2f + Ink.capHeight(label) / 2f;
        int numColor = invert > 0 ? Colors.mix(look.style.accent, inkNow(), invert) : look.style.accent;
        number.setColor(numColor);
        canvas.drawText(num, w - numW - pad, base, number);
        if (!title) return;
        float titleBase = base + look.ctx.px(look.titleOffsetY);
        label.setColor(inkNow());
        float titleX = pad + look.ctx.px(look.titleOffsetX);
        canvas.drawText(fittedLabel, titleX, titleBase, label);
        // Leader dots on a pitch anchored to the parent, so dots line up between columns.
        float pitch = Math.max(4f, size * 0.3f);
        float r = Math.max(1f, size * 0.04f);
        float start = titleX + Ink.width(label, fittedLabel) + size * 0.4f;
        float end = w - numW - pad - size * 0.4f;
        fill.setColor(Colors.mix(look.style.muted, inkNow(), invert));
        float offset = getLeft() % pitch;
        for (float x = (float) Math.ceil((start + offset) / pitch) * pitch - offset; x <= end; x += pitch) {
            canvas.drawCircle(x, titleBase - r, r, fill);
        }
    }

    // ---- row: departure board --------------------------------------------------------------

    private void drawRow(Canvas canvas, int w, int h, boolean relayout) {
        drawFillRect(canvas, w, h);
        Style s = look.style;
        float d = h * 0.56f;
        float padL = h * 0.24f;
        float cy = h / 2f;
        // Colored bullet with the two-digit index.
        int bulletColor = look.bullet(index);
        fill.setColor(bulletColor);
        canvas.drawCircle(padL + d / 2f, cy, d / 2f, fill);
        String idx = ClockText.two((index + 1) % 100);
        number.setTextSize(d * 0.42f);
        number.setColor(Colors.bestInk(bulletColor, 0xFF0B0B0B, 0xFFFFFFFF));
        float iw = Ink.width(number, idx);
        canvas.drawText(idx, padL + d / 2f - iw / 2f, cy + Ink.figureHeight(number) / 2f, number);

        String status = s.font2.apply(isFocused() ? "Now" : "Ready");
        second.setTextSize(Math.max(s.font2.sizePx, h * 0.16f));
        second.setColor(isFocused() ? Colors.mix(s.accent, inkNow(), invert) : Colors.mix(s.muted, inkNow(), invert));
        float sw = Ink.width(second, status);
        float padR = h * 0.3f;
        float textX = padL + d + h * 0.26f;
        float titleSize = look.titleSizePx(Math.min(s.font.sizePx, h * 0.46f));
        boolean title = look.titleVisible("row", false);
        if (relayout) {
            label.setTextSize(titleSize);
            fittedLabel = Ink.fitLine(label, name(), w - textX - padR - second.measureText("ON SCREEN") - h * 0.4f, 0.8f);
        }
        if (title) {
            label.setColor(inkNow());
            canvas.drawText(fittedLabel, textX + look.ctx.px(look.titleOffsetX),
                    cy + Ink.capHeight(label) / 2f + look.ctx.px(look.titleOffsetY), label);
        }
        canvas.drawText(status, w - padR - sw, cy + Ink.capHeight(second) / 2f, second);
    }

    // ---- swatch: Bauhaus color block --------------------------------------------------------

    private void drawSwatch(Canvas canvas, int w, int h, boolean relayout) {
        Style s = look.style;
        int bg = fillNow();
        fill.setColor(bg);
        frame.set(0, 0, w, h);
        canvas.drawRoundRect(frame, look.radius, look.radius, fill);
        float m = Math.min(w, h);
        float pad = m * 0.09f;
        int ink = inkNow();
        // Small index top-left in font2, app icon top-right.
        second.setTextSize(Math.max(s.font2.sizePx, m * 0.07f));
        second.setColor(Colors.fade(ink, 0.7f));
        canvas.drawText(ClockText.two(index + 1), pad, pad + Ink.capHeight(second), second);
        if (look.showIcon && icon != null) {
            int is = Math.round(Math.min(look.iconSize, m * 0.2f));
            int x = Math.round(w - pad - is + look.ctx.px(look.iconOffsetX));
            int y = Math.round(pad + look.ctx.px(look.iconOffsetY));
            icon.setBounds(x, y, x + is, y + is);
            icon.draw(canvas);
        }
        boolean title = look.titleVisible("swatch", false);
        if (title) {
            if (relayout || swatchLayout == null) {
                float maxH = h * 0.56f, maxW = w - 2 * pad;
                float size = look.titleSizePx(Math.min(s.font.sizePx, h * 0.26f));
                String text = name();
                int maxLines = look.titleMaxLines > 0 ? look.titleMaxLines : 2;
                float lineSpacing = look.titleLineSpacing >= 0 ? look.titleLineSpacing : 0.92f;
                for (int i = 0; i < 12; i++) {
                    label.setTextSize(size);
                    float longest = 0;
                    for (String word : text.split("\\s+")) longest = Math.max(longest, Ink.width(label, word));
                    StaticLayout l = StaticLayout.Builder.obtain(text, 0, text.length(), label, (int) Math.max(1, maxW))
                            .setLineSpacing(0, lineSpacing).setIncludePad(false).setMaxLines(maxLines)
                            .setEllipsize(TextUtils.TruncateAt.END).setAlignment(Layout.Alignment.ALIGN_NORMAL).build();
                    swatchLayout = l;
                    if (longest <= maxW && l.getHeight() <= maxH && l.getEllipsisCount(l.getLineCount() - 1) == 0) break;
                    size *= 0.9f;
                }
            }
            label.setColor(ink);
            StaticLayout l = swatchLayout;
            int lastLine = l.getLineCount() - 1;
            float bottomInk = l.getLineBaseline(lastLine);
            canvas.save();
            canvas.translate(pad + look.ctx.px(look.titleOffsetX),
                    h - pad - bottomInk + look.ctx.px(look.titleOffsetY));
            l.draw(canvas);
            canvas.restore();
        }
    }

    /**
     * Circle and icon tiles glow around the plate/icon, not around the label below it; banner and
     * poster tiles report their art frame and its real corner radius so focus rings hug it.
     */
    @Override
    public float focusShape(android.graphics.RectF out) {
        if (look.kind.equals("shard")) {
            out.set(0, 0, getWidth(), getHeight() * SHARD_CARD);
            return 0;
        }
        if (look.kind.equals("banner") || look.kind.equals("poster")) {
            float aspect = look.kind.equals("banner") ? 16f / 9f : 2f / 3f;
            float availH = getHeight() - look.labelBand();
            float fw = Math.min(getWidth(), availH * aspect), fh = fw / aspect;
            float left = (getWidth() - fw) / 2f, top = Math.max(0, (availH - fh) / 2f);
            out.set(left, top, left + fw, top + fh);
            return Math.min(look.radius, fh * 0.2f);
        }
        if (!look.kind.equals("circle") && !look.kind.equals("icon")) {
            out.set(0, 0, getWidth(), getHeight());
            return look.radius;
        }
        float band = look.labelBand();
        int w = getWidth(), h = getHeight();
        float size = Math.min(look.iconSize, Math.min(w, h - band));
        float top = Math.max(0, (h - band - size) / 2f);
        out.set(w / 2f - size / 2f, top, w / 2f + size / 2f, top + size);
        return look.kind.equals("circle") ? size / 2f : size * 0.2f;
    }

    @Override
    public boolean focusOutline(android.graphics.Path out) {
        if (!look.kind.equals("shard") || getWidth() <= 0) return false;
        float ch = getHeight() * SHARD_CARD, slant = shardSlant(getWidth(), ch);
        out.moveTo(0, 0);
        out.lineTo(getWidth() - slant, 0);
        out.lineTo(getWidth(), ch);
        out.lineTo(slant, ch);
        out.close();
        return true;
    }

    // ---- shard: a slanted card standing on a mirror floor ------------------------------------

    /** Share of the tile height taken by the card; the rest is its reflection on the floor. */
    static final float SHARD_CARD = 0.8f;

    static float shardSlant(float w, float ch) {
        return Math.min(w * 0.3f, ch * 0.24f);
    }

    private final android.graphics.Path shardPath = new android.graphics.Path();
    private final Paint shardEdge = new Paint(Paint.ANTI_ALIAS_FLAG);

    /**
     * The card and its reflection are composed once per size into one bitmap and drawn through a
     * single anti-aliased path with that bitmap as its shader, so the diagonal edges stay smooth
     * and a focus change or a scroll never re-renders the art.
     */
    private void drawShard(Canvas canvas, int w, int h) {
        float ch = h * SHARD_CARD, slant = shardSlant(w, ch);
        float gap = shardGap(h), rh = shardReflectionHeight(h, ch, gap), k = ch > 0 ? rh / ch : 0;
        ensureShard(w, h, ch, slant, gap, rh);
        if (artPaint == null) return;
        shardPath.rewind();
        shardPath.moveTo(0, 0);
        shardPath.lineTo(w - slant, 0);
        shardPath.lineTo(w, ch);
        shardPath.lineTo(slant, ch);
        shardPath.close();
        if (rh > 0 && look.reflectionOpacity > 0) {
            shardPath.moveTo(slant, ch + gap);
            shardPath.lineTo(w, ch + gap);
            shardPath.lineTo(w - slant * k, ch + gap + rh);
            shardPath.lineTo(slant - slant * k, ch + gap + rh);
            shardPath.close();
        }
        canvas.drawPath(shardPath, artPaint);
        if (!look.rim || look.rimOpacity <= 0) return;
        // Rim light along the top edge and a hairline down the leading edge.
        shardEdge.setStyle(Paint.Style.STROKE);
        shardEdge.setStrokeWidth(Math.max(1f, look.ctx.px(2)));
        shardEdge.setColor(Colors.withAlpha(look.style.color, Math.round(0x38 * look.rimOpacity)));
        canvas.drawLine(look.ctx.px(2), look.ctx.px(1), w - slant, look.ctx.px(1), shardEdge);
        shardEdge.setColor(Colors.withAlpha(look.style.color, Math.round(0x1C * look.rimOpacity)));
        canvas.drawLine(0, 0, slant, ch, shardEdge);
    }

    private float shardGap(int h) {
        return look.reflectionGap >= 0 ? look.ctx.px(look.reflectionGap) : Math.max(2f, h * 0.012f);
    }

    private float shardReflectionHeight(int h, float ch, float gap) {
        float available = Math.max(0, h - ch - gap);
        if (!look.reflection || available <= 0 || look.reflectionOpacity <= 0) return 0;
        return look.reflectionHeight < 0
                ? available
                : Math.min(available, h * look.reflectionHeight);
    }

    private void ensureShard(int w, int h, float ch, float slant, float gap, float rh) {
        String signature = Look.signature(look.kind, index, app.color, look.iconSize,
                look.radiusExplicit, look.props);
        if (art != null && art.getWidth() == w && art.getHeight() == h && signature.equals(artSignature)) return;
        if (art != null) art.recycle();
        artSignature = null;
        art = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(art);
        int saved = c.save();
        c.clipRect(0, 0, w, ch);
        composeCard(c, w, ch, slant);
        c.restoreToCount(saved);
        if (rh > 0) {
            // The floor: the card mirrored below its foot, fading out with depth.
            saved = c.save();
            c.clipRect(0, ch + gap, w, ch + gap + rh);
            c.translate(0, 2 * ch + gap);
            c.scale(1, -1);
            composeCard(c, w, ch, slant);
            c.restoreToCount(saved);
            Paint fade = new Paint();
            fade.setShader(new android.graphics.LinearGradient(0, ch + gap, 0, ch + gap + rh,
                    Colors.withAlpha(0x000000, Math.round(0x5C * look.reflectionOpacity)),
                    0x00000000, Shader.TileMode.CLAMP));
            fade.setXfermode(new android.graphics.PorterDuffXfermode(android.graphics.PorterDuff.Mode.DST_IN));
            c.drawRect(0, ch + gap, w, ch + gap + rh, fade);
        }
        artPaint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
        artPaint.setShader(new BitmapShader(art, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP));
        artSignature = signature;
    }

    /** One card, unclipped (the path cuts the slant): body, art, watermark, hex, title, badge. */
    private void composeCard(Canvas c, float w, float ch, float slant) {
        Style s = look.style;
        int body = look.bodyFill(look.swatch(index, app));
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
        p.setShader(new android.graphics.LinearGradient(0, 0, w * 0.3f, ch,
                Colors.lift(body, 0.08f), Colors.deepen(body, 0.3f), Shader.TileMode.CLAMP));
        c.drawRect(0, 0, w, ch, p);
        p.setShader(null);
        // Key art across the top, cover-cropped, dissolving into the body.
        float artH = ch * look.artHeight;
        if (look.art && artH > 0 && look.artOpacity > 0) {
            if (banner != null && banner.getIntrinsicWidth() > 0 && banner.getIntrinsicHeight() > 0) {
                float iw = banner.getIntrinsicWidth(), ih = banner.getIntrinsicHeight();
                float scale = Math.max(w / iw, artH / ih);
                int dw = Math.round(iw * scale), dh = Math.round(ih * scale);
                int l = Math.round((w - dw) / 2f + look.ctx.px(look.iconOffsetX));
                int t = Math.round((artH - dh) / 2f + look.ctx.px(look.iconOffsetY));
                banner.setBounds(l, t, l + dw, t + dh);
                banner.setAlpha(Math.round(0xD8 * look.artOpacity));
                banner.draw(c);
                banner.setAlpha(0xFF);
            } else if (icon != null && look.showIcon) {
                float is = artH * 0.46f;
                int l = Math.round(w * 0.56f - is / 2f + look.ctx.px(look.iconOffsetX));
                int t = Math.round(artH * 0.44f - is / 2f + look.ctx.px(look.iconOffsetY));
                int alpha = Math.round(0xFF * look.artOpacity);
                icon.setAlpha(alpha);
                icon.setBounds(l, t, l + Math.round(is), t + Math.round(is));
                icon.draw(c);
                icon.setAlpha(0xFF);
            }
            if (look.artDissolve > 0.001f) {
                float end = artH * 1.02f;
                float start = artH * (1.02f - 0.67f * look.artDissolve);
                p.setShader(new android.graphics.LinearGradient(0, start, 0, end,
                        Colors.withAlpha(body, 0), body, Shader.TileMode.CLAMP));
                c.drawRect(0, 0, w, end, p);
                p.setShader(null);
            }
        }
        if (look.sideShade) {
            float edge = Look.sideShadeEdge(w, look.sideShadeExtent);
            int alpha = Look.sideShadeStartAlpha(look.sideShadeOpacity);
            if (edge > 0 && alpha > 0) {
                // The gradient ends transparent at the draw edge, not at the card edge, so no hard
                // dark-to-light seam is left between neighbouring cards.
                p.setShader(new android.graphics.LinearGradient(0, 0, edge, 0,
                        Colors.withAlpha(Colors.deepen(body, 0.5f), alpha),
                        Colors.withAlpha(body, Look.SIDE_SHADE_END_ALPHA), Shader.TileMode.CLAMP));
                c.drawRect(0, 0, edge, ch, p);
                p.setShader(null);
            }
        }
        // Watermark: the name huge and tilted, barely there, like a sponsor's paint on the panel.
        if (look.watermark && look.watermarkOpacity > 0) {
            TextPaint mark = new TextPaint(label);
            mark.setTextSize(ch * look.watermarkSize);
            mark.setColor(Colors.withAlpha(s.color, Math.round(0x0E * look.watermarkOpacity)));
            c.save();
            c.rotate(look.watermarkAngle, w * 0.5f, ch * 0.55f);
            c.drawText(name(), w * look.watermarkX, ch * look.watermarkY, mark);
            c.restore();
        }
        // A hexagon plate, as on rally stage boards.
        if (look.hexOrnament && look.hexOpacity > 0 && look.hexSize > 0) {
            float hr = ch * look.hexSize, hx = w - slant * 0.35f - hr * 1.9f, hy = ch * 0.17f;
            android.graphics.Path hex = new android.graphics.Path();
            for (int i = 0; i < 6; i++) {
                double a = Math.PI / 3 * i;
                float x = hx + hr * (float) Math.cos(a), y = hy + hr * (float) Math.sin(a);
                if (i == 0) hex.moveTo(x, y); else hex.lineTo(x, y);
            }
            hex.close();
            p.setColor(Colors.withAlpha(look.hexColor, Math.round(0x24 * look.hexOpacity)));
            c.drawPath(hex, p);
        }
        // Title, up to the authored lines, shrinking to fit, on the left of the card.
        float pad = w * 0.075f, x0 = slant * 0.62f + pad;
        float maxW = w - slant - x0 + slant * 0.5f - pad * 0.6f;
        String text = name();
        float size = look.titleSize > 0 ? look.ctx.px(look.titleSize) : Math.min(s.font.sizePx, ch * 0.13f);
        int maxLines = look.titleMaxLines > 0 ? look.titleMaxLines : 2;
        float lineSpacing = look.titleLineSpacing >= 0 ? look.titleLineSpacing : 0.9f;
        StaticLayout layout = null;
        boolean title = look.titleVisible("shard", true);
        if (title) {
            for (int i = 0; i < 12; i++) {
                label.setTextSize(size);
                float longest = 0;
                for (String word : text.split("\\s+")) longest = Math.max(longest, Ink.width(label, word));
                layout = StaticLayout.Builder.obtain(text, 0, text.length(), label, (int) Math.max(1, maxW))
                        .setLineSpacing(0, lineSpacing).setIncludePad(false).setMaxLines(maxLines)
                        .setEllipsize(TextUtils.TruncateAt.END).setAlignment(Layout.Alignment.ALIGN_NORMAL).build();
                if (longest <= maxW && layout.getEllipsisCount(layout.getLineCount() - 1) == 0) break;
                size *= 0.92f;
            }
        }
        float captionY = ch * 0.79f + look.ctx.px(look.captionOffsetY);
        String caption = look.caption.isEmpty() ? "" : s.font2.apply(look.caption.replace("{n}", ClockText.two((index + 1) % 100)));
        if (title) {
            float titleBottom = caption.isEmpty() ? ch * 0.8f : captionY - look.captionSizePx(s.font2.sizePx) * 1.25f;
            label.setColor(s.color);
            if (look.titleShadow && look.titleShadowOpacity > 0) {
                label.setShadowLayer(ch * 0.02f, 0, ch * 0.006f,
                        Colors.withAlpha(0x000000, Math.round(0x99 * look.titleShadowOpacity)));
            }
            c.save();
            c.translate(x0 + look.ctx.px(look.titleOffsetX),
                    titleBottom - layout.getLineBaseline(layout.getLineCount() - 1)
                            + look.ctx.px(look.titleOffsetY));
            layout.draw(c);
            c.restore();
            label.clearShadowLayer();
        }
        if (!caption.isEmpty()) {
            second.setTextSize(look.captionSizePx(s.font2.sizePx));
            second.setColor(s.muted);
            c.drawText(Ink.fitLine(second, caption, maxW, 0.8f),
                    x0 + slant * 0.06f + look.ctx.px(look.captionOffsetX), captionY, second);
        }
        // Rule, then the app's icon at the foot (the discipline logo slot), in a keyline box when iconFrame.
        float ruleY = ch * 0.84f;
        float ruleStart = x0 + slant * 0.1f;
        int inset = look.footerRuleInset < 0 ? -1 : Math.round(look.ctx.px(look.footerRuleInset));
        float ruleEnd = Look.footerRuleEnd(w, ch, slant,
                Look.drawsIndexBadge(look.kind, look.showIndexBadge), inset);
        float thickness = look.footerRuleThickness > 0 ? Math.max(1f, look.ctx.px(look.footerRuleThickness)) : 0;
        if (thickness > 0 && look.footerRuleOpacity > 0) {
            p.setColor(Colors.withAlpha(look.footerRuleColor, Math.round(0xFF * look.footerRuleOpacity)));
            c.drawRect(ruleStart, ruleY, Math.max(ruleStart + 1f, ruleEnd), ruleY + thickness, p);
        }
        float box = ch * 0.085f, bx = x0 + slant * 0.14f + look.ctx.px(look.iconOffsetX);
        float by = ch * 0.875f + look.ctx.px(look.iconOffsetY);
        if (icon != null && look.showIcon && by + box < ch && look.iconFrame) {
            Paint keyline = Ink.stroke(Colors.withAlpha(s.color, 0xB0), Math.max(1f, look.ctx.px(2)));
            c.drawRect(bx, by, bx + box * 1.9f, by + box, keyline);
            int is = Math.round(box * 0.78f);
            int il = Math.round(bx + box * 0.95f - is / 2f), it = Math.round(by + (box - is) / 2f);
            icon.setBounds(il, it, il + is, it + is);
            icon.draw(c);
        } else if (icon != null && look.showIcon && by + box < ch) {
            int is = Math.round(box);
            int il = Math.round(bx), it = Math.round(by);
            icon.setBounds(il, it, il + is, it + is);
            icon.draw(c);
        }
        // Accent triangle in the foot corner, carrying the index (decorative; showIndexBadge).
        if (Look.drawsIndexBadge(look.kind, look.showIndexBadge)) {
            float th = ch * 0.27f, bw = th * 1.25f;
            android.graphics.Path tri = new android.graphics.Path();
            float ax = w - slant * (th / ch) - bw * 0.42f;
            tri.moveTo(w - bw, ch);
            tri.lineTo(ax, ch - th);
            tri.lineTo(w, ch);
            tri.close();
            p.setColor(s.accent | 0xFF000000);
            c.drawPath(tri, p);
            TextPaint num = new TextPaint(number);
            num.setTextSize(th * 0.26f);
            num.setColor(Colors.bestInk(s.accent | 0xFF000000, 0xFF14160F, 0xFFFFFFFF));
            String n = ClockText.two((index + 1) % 100);
            float nw = Ink.width(num, n);
            c.drawText(n, (w - bw + ax + w) / 3f - nw / 2f, ch - th * 0.14f, num);
        }
    }

    // ---- icon / circle -----------------------------------------------------------------------

    private void drawIcon(Canvas canvas, int w, int h, boolean relayout, boolean plate) {
        Style s = look.style;
        float band = look.labelBand();
        float size = Math.min(look.iconSize, Math.min(w, h - band));
        float cx = w / 2f;
        float top = Math.max(0, (h - band - size) / 2f);
        if (plate) {
            fill.setColor(fillNow());
            canvas.drawCircle(cx, top + size / 2f, size / 2f, fill);
            if (invert <= 0) canvas.drawCircle(cx, top + size / 2f, size / 2f - plateEdge.getStrokeWidth() / 2f, plateEdge);
        }
        if (look.showIcon) {
            if (icon != null) {
                float is = plate ? size * 0.58f : size;
                int l = Math.round(cx - is / 2f + look.ctx.px(look.iconOffsetX));
                int t = Math.round(top + size / 2f - is / 2f + look.ctx.px(look.iconOffsetY));
                icon.setBounds(l, t, l + Math.round(is), t + Math.round(is));
                icon.draw(canvas);
            } else {
                drawMonogram(canvas, cx + look.ctx.px(look.iconOffsetX),
                        top + size / 2f + look.ctx.px(look.iconOffsetY), size * (plate ? 0.5f : 0.7f));
            }
        }
        if (look.bandLabels()) {
            float titleSize = look.titleSizePx(s.font.sizePx);
            if (relayout) {
                label.setTextSize(titleSize);
                fittedLabel = Ink.fitLine(label, name(), w, 0.8f);
            }
            label.setColor(plate ? s.color : inkNow());
            float tw = Ink.width(label, fittedLabel);
            float base = top + size + s.font.sizePx * 0.55f + Ink.capHeight(label);
            canvas.drawText(fittedLabel, cx - tw / 2f + look.ctx.px(look.titleOffsetX),
                    base + look.ctx.px(look.titleOffsetY), label);
        }
    }

    private void drawMonogram(Canvas canvas, float cx, float cy, float size) {
        String letter = app.label.isEmpty() ? "?" : app.label.substring(0, 1).toUpperCase(Locale.getDefault());
        TextPaint p = new TextPaint(label);
        p.setTextSize(size * 0.62f);
        p.setColor(look.style.color);
        float tw = Ink.width(p, letter);
        canvas.drawText(letter, cx - tw / 2f, cy + Ink.capHeight(p) / 2f, p);
    }

    // ---- banner / poster ---------------------------------------------------------------------

    private void drawFramed(Canvas canvas, int w, int h, boolean relayout, float aspect) {
        Style s = look.style;
        boolean band = look.bandLabels();
        float bandH = look.labelBand();
        float availH = h - bandH;
        float fw = Math.min(w, availH * aspect), fh = fw / aspect;
        float left = (w - fw) / 2f, top = Math.max(0, (availH - fh) / 2f);
        frame.set(left, top, left + fw, top + fh);
        float radius = Math.min(look.radius, fh * 0.2f);
        if (banner != null) {
            ensureArt(Math.round(fw), Math.round(fh));
            canvas.save();
            canvas.translate(left, top);
            frame.set(0, 0, fw, fh);
            canvas.drawRoundRect(frame, radius, radius, artPaint);
            canvas.restore();
            frame.set(left, top, left + fw, top + fh);
        } else {
            int bg = Colors.deepen(app.color | 0xFF000000, 0.2f);
            fill.setColor(bg);
            canvas.drawRoundRect(frame, radius, radius, fill);
            float is = Math.min(fw, fh) * 0.4f;
            float iy = top + fh * (band ? 0.5f : 0.42f);
            if (look.showIcon) {
                if (icon != null) {
                    int l = Math.round(left + fw / 2f - is / 2f + look.ctx.px(look.iconOffsetX));
                    int t = Math.round(iy - is / 2f + look.ctx.px(look.iconOffsetY));
                    icon.setBounds(l, t, l + Math.round(is), t + Math.round(is));
                    icon.draw(canvas);
                } else {
                    drawMonogram(canvas, left + fw / 2f + look.ctx.px(look.iconOffsetX),
                            iy + look.ctx.px(look.iconOffsetY), is * 0.7f);
                }
            }
            if (!band && look.titleVisible(look.kind, false)) {
                TextPaint p = new TextPaint(label);
                p.setTextSize(look.titleSizePx(Math.min(s.font.sizePx, fh * 0.12f)));
                p.setColor(Colors.bestInk(bg, 0xFF101010, 0xFFF6F6F6));
                String t = Ink.fitLine(p, name(), fw * 0.86f, 0.8f);
                float tw = Ink.width(p, t);
                canvas.drawText(t, left + (fw - tw) / 2f + look.ctx.px(look.titleOffsetX),
                        top + fh * 0.82f + Ink.capHeight(p) / 2f + look.ctx.px(look.titleOffsetY), p);
            }
        }
        if (band) {
            float titleSize = look.titleSizePx(s.font.sizePx);
            if (relayout) {
                label.setTextSize(titleSize);
                fittedLabel = Ink.fitLine(label, name(), w, 0.8f);
            }
            label.setColor(s.color);
            float tw = Ink.width(label, fittedLabel);
            float x = Ink.alignX(s.align, left, left + fw, tw);
            canvas.drawText(fittedLabel, Math.max(0, x) + look.ctx.px(look.titleOffsetX),
                    top + fh + s.font.sizePx * 0.55f + Ink.capHeight(label)
                            + look.ctx.px(look.titleOffsetY), label);
        }
    }

    /** Renders the banner once per size, cover-cropped, into a shader for anti-aliased corners. */
    private void ensureArt(int fw, int fh) {
        if (fw <= 0 || fh <= 0) return;
        if (art != null && art.getWidth() == fw && art.getHeight() == fh) return;
        if (art != null) art.recycle();
        artSignature = null;
        art = Bitmap.createBitmap(fw, fh, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(art);
        int iw = banner.getIntrinsicWidth(), ih = banner.getIntrinsicHeight();
        if (iw <= 0 || ih <= 0) {
            bounds.set(0, 0, fw, fh);
        } else if (fh > fw * 1.1f && iw > ih) {
            // A landscape banner in a portrait (poster) frame: cover-cropping would cut the logo
            // apart. Fill with the banner's own backdrop (its corner colour) and fit it whole
            // across the middle, so the poster still reads as one piece of art.
            Bitmap probe = Bitmap.createBitmap(16, 9, Bitmap.Config.ARGB_8888);
            banner.setBounds(0, 0, 16, 9);
            banner.draw(new Canvas(probe));
            int edge = probe.getPixel(0, 0) | 0xFF000000;
            probe.recycle();
            c.drawColor(edge);
            float scale = fw / (float) iw;
            int dh = Math.round(ih * scale);
            int t = (fh - dh) / 2;
            bounds.set(0, t, fw, t + dh);
        } else {
            float scale = Math.max(fw / (float) iw, fh / (float) ih);
            int dw = Math.round(iw * scale), dh = Math.round(ih * scale);
            int l = (fw - dw) / 2, t = (fh - dh) / 2;
            bounds.set(l, t, l + dw, t + dh);
        }
        banner.setBounds(bounds);
        banner.draw(c);
        artPaint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
        BitmapShader shader = new BitmapShader(art, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP);
        shader.setLocalMatrix(new Matrix());
        artPaint.setShader(shader);
    }

    @Override
    protected void onDetachedFromWindow() {
        super.onDetachedFromWindow();
        if (art != null) {
            art.recycle();
            art = null;
            artPaint = null;
            artSignature = null;
        }
    }
}
