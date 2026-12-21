package com.gathin.tvhome.design.widgets;

import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.Canvas;
import android.view.Gravity;
import android.view.View;
import android.view.animation.DecelerateInterpolator;

import java.util.ArrayList;
import java.util.List;

/**
 * Lays out app tiles for {@code dock} (one row, or a grid with {@code columns}) and
 * {@code applist} (a grid of {@code columns} × visible {@code rows} that scrolls by whole rows,
 * smoothly, to keep the focused tile in view, with soft fading edges). A {@code horizontal}
 * applist is one row of every app, {@code columns} tiles wide, that glides sideways and keeps the
 * focused tile in the second slot, like a console carousel.
 */
final class TileGrid extends FocusGrid {
    private final AppTileView.Look look;
    private final List<AppTileView> tiles = new ArrayList<>();
    private final int columnsProp;
    private final int rowsProp;
    private final float spacing;
    private final boolean scrolls;
    private final boolean horizontal;
    private static final float HEADROOM = 0.07f;
    private final int align, valign;
    private float colPitch;
    private int visibleCols = 1;
    private int firstCol;
    private float contentW;

    private int cols = 1;
    private float rowPitch;
    private int visibleRows = 1;
    private int totalRows = 1;
    private int firstRow;
    private float contentH;
    private float rowGap;
    private ValueAnimator scroller;
    /** Horizontal carousel: room after the last tile once the end is reached. */
    private float endPadding;

    void setEndPadding(float px) {
        endPadding = Math.max(0, px);
        requestLayout();
    }

    /** Scroll for a first visible column; at the end the row slides on by {@link #endPadding}. */
    private int columnScroll(int first) {
        int last = Math.max(0, tiles.size() - visibleCols);
        if (first < last || endPadding <= 0) return Math.round(first * colPitch);
        return Math.round(Math.max(0, contentW + endPadding - getWidth()));
    }

    TileGrid(Context c, AppTileView.Look look, int columns, int rows, float spacing, boolean scrolls,
            boolean horizontal) {
        super(c);
        this.horizontal = scrolls && horizontal;
        this.look = look;
        this.columnsProp = Math.max(0, columns);
        this.rowsProp = Math.max(0, rows);
        this.spacing = Math.max(0, spacing);
        this.scrolls = scrolls;
        this.align = look.style.align;
        this.valign = look.style.valign;
        setWillNotDraw(false);
        if (this.horizontal) {
            setHorizontalFadingEdgeEnabled(true);
            setFadingEdgeLength(Math.round(look.ctx.px(90)));
        } else if (scrolls) {
            setVerticalFadingEdgeEnabled(true);
            setFadingEdgeLength(Math.round(look.ctx.px(36)));
        }
    }

    void setTiles(List<AppTileView> next) {
        removeAllViews();
        tiles.clear();
        items.clear();
        tiles.addAll(next);
        for (AppTileView t : tiles) addView(t);
        firstRow = 0;
        firstCol = 0;
        scrollTo(0, 0);
        requestLayout();
    }

    @Override
    protected int columns() {
        return cols;
    }

    @Override
    protected void onMeasure(int widthSpec, int heightSpec) {
        int w = MeasureSpec.getSize(widthSpec), h = MeasureSpec.getSize(heightSpec);
        setMeasuredDimension(w, h);
    }

    @Override
    protected void onLayout(boolean changed, int l, int t, int r, int b) {
        float W = r - l, H = b - t;
        items.clear();
        int n = tiles.size();
        if (n == 0 || W <= 0 || H <= 0) return;
        if ("text".equals(look.kind) && columnsProp == 0 && !scrolls) {
            flow(W, H);
            return;
        }
        if (horizontal) {
            carousel(W, H);
            return;
        }
        float cellW, cellH;
        int rows;
        if (columnsProp > 0) {
            cols = columnsProp;
        } else if (scrolls) {
            cols = 5;
        } else {
            float natW = look.naturalWidth(H);
            cols = Math.max(1, (int) Math.floor((W + spacing) / (natW + spacing)));
        }
        cols = Math.max(1, scrolls ? cols : Math.min(cols, n));
        float gridCellW = (W - (cols - 1) * spacing) / cols;
        cellW = columnsProp > 0 || scrolls ? gridCellW : Math.min(gridCellW, look.naturalWidth(H));
        float natH = look.naturalHeight(cellW);
        // Lines of text stack closer than the horizontal spacing between columns.
        boolean lines = "text".equals(look.kind) || "index".equals(look.kind) || "row".equals(look.kind);
        float gap = lines ? Math.min(spacing, natH * 0.3f) : spacing;
        rowGap = gap;
        totalRows = (n + cols - 1) / cols;
        if (scrolls) {
            visibleRows = rowsProp > 0 ? rowsProp
                    : Math.max(1, (int) Math.floor((H + gap) / (Math.min(natH, H) + gap)));
            cellH = (H - (visibleRows - 1) * gap) / visibleRows;
            rows = totalRows;
        } else {
            int maxRows = Math.max(1, (int) Math.floor((H + gap) / (Math.min(natH, H) + gap)));
            rows = Math.min(totalRows, maxRows);
            cellH = Math.min(natH, (H - (rows - 1) * gap) / rows);
            if (rows == 1) cellH = Math.min(H, natH);
            visibleRows = rows;
            totalRows = rows;
        }
        rowPitch = cellH + gap;
        int shown = scrolls ? n : Math.min(n, rows * cols);
        float gridW = cols * cellW + (cols - 1) * spacing;
        float x0 = Ink.alignX(align, 0, W, gridW);
        float y0 = !scrolls && rows == 1 ? Ink.alignY(valign, 0, H, cellH) : 0;
        if (!scrolls && rows > 1) y0 = Ink.alignY(valign, 0, H, rows * cellH + (rows - 1) * gap);
        for (int i = 0; i < n; i++) {
            AppTileView tile = tiles.get(i);
            if (i >= shown) {
                tile.setVisibility(GONE);
                continue;
            }
            tile.setVisibility(VISIBLE);
            int row = i / cols, col = i % cols;
            float x = x0 + col * (cellW + spacing);
            float y = y0 + row * rowPitch;
            place(tile, x, y, cellW, cellH);
            items.add(tile);
        }
        contentH = totalRows * rowPitch - gap;
        if (scrolls) {
            firstRow = Math.max(0, Math.min(firstRow, Math.max(0, totalRows - visibleRows)));
            scrollTo(0, Math.round(firstRow * rowPitch));
        }
    }

    /**
     * One row of every tile, {@code columns} visible (default 4), scrolled sideways. The top
     * {@link #HEADROOM} of the rect stays free so a focused tile can grow without leaving it (a
     * posed widget is drawn in a layer that clips to its rect).
     */
    private void carousel(float W, float H) {
        int n = tiles.size();
        cols = n;
        visibleCols = Math.max(1, columnsProp > 0 ? columnsProp : 4);
        float cellW = (W - (visibleCols - 1) * spacing) / visibleCols;
        float top = H * HEADROOM;
        // Slanted shards nest: spacing is the visible gap between one card's trailing edge and the
        // next one's leading edge, not between their bounding boxes.
        float nest = look.kind.equals("shard")
                ? AppTileView.shardSlant(cellW, (H - top) * AppTileView.SHARD_CARD) : 0;
        colPitch = cellW + spacing - nest;
        for (int i = 0; i < n; i++) {
            AppTileView tile = tiles.get(i);
            tile.setVisibility(VISIBLE);
            place(tile, i * colPitch, top, cellW, H - top);
            items.add(tile);
        }
        contentW = n > 0 ? (n - 1) * colPitch + cellW : 0;
        firstCol = Math.max(0, Math.min(firstCol, Math.max(0, n - visibleCols)));
        scrollTo(columnScroll(firstCol), 0);
    }

    /** {@code text} tiles in one row at their natural widths; tiles that don't fit are hidden. */
    private void flow(float W, float H) {
        float h = Math.min(H, look.naturalHeight(0));
        float[] widths = new float[tiles.size()];
        float total = 0;
        int count = 0;
        for (int i = 0; i < tiles.size(); i++) {
            widths[i] = tiles.get(i).textWidth();
            float next = total + (count > 0 ? spacing : 0) + widths[i];
            if (next > W) break;
            total = next;
            count++;
        }
        cols = Math.max(1, count);
        float x = Ink.alignX(align, 0, W, total);
        float y = Ink.alignY(valign == Gravity.TOP ? Gravity.CENTER_VERTICAL : valign, 0, H, h);
        for (int i = 0; i < tiles.size(); i++) {
            AppTileView tile = tiles.get(i);
            if (i >= count) {
                tile.setVisibility(GONE);
                continue;
            }
            tile.setVisibility(VISIBLE);
            place(tile, x, y, widths[i], h);
            items.add(tile);
            x += widths[i] + spacing;
        }
    }

    private static void place(View v, float x, float y, float w, float h) {
        int l = Math.round(x), t = Math.round(y), r = Math.round(x + w), b = Math.round(y + h);
        v.measure(MeasureSpec.makeMeasureSpec(r - l, MeasureSpec.EXACTLY),
                MeasureSpec.makeMeasureSpec(b - t, MeasureSpec.EXACTLY));
        v.layout(l, t, r, b);
        v.setPivotX((r - l) / 2f);
        v.setPivotY(v instanceof AppTileView tile ? tile.pivotY(b - t) : (b - t) / 2f);
    }

    @Override
    protected void reveal(int index) {
        if (horizontal) {
            revealColumn(index);
            return;
        }
        if (!scrolls || rowPitch <= 0) return;
        int row = index / Math.max(1, cols);
        int first = firstRow;
        if (row < first) first = row;
        else if (row >= first + visibleRows) first = row - visibleRows + 1;
        first = Math.max(0, Math.min(first, Math.max(0, totalRows - visibleRows)));
        if (first == firstRow) return;
        firstRow = first;
        int target = Math.round(first * rowPitch);
        if (scroller != null) scroller.cancel();
        scroller = ValueAnimator.ofInt(getScrollY(), target);
        scroller.setDuration(260);
        scroller.setInterpolator(new DecelerateInterpolator(1.6f));
        scroller.addUpdateListener(a -> scrollTo(0, (int) a.getAnimatedValue()));
        scroller.start();
    }

    /** Keeps the focused tile in the second slot (the first at the start), gliding there. */
    private void revealColumn(int index) {
        if (colPitch <= 0) return;
        int anchor = visibleCols >= 3 ? 1 : 0;
        int first = Math.max(0, Math.min(index - anchor, Math.max(0, tiles.size() - visibleCols)));
        if (first == firstCol) return;
        firstCol = first;
        int target = columnScroll(first);
        if (scroller != null) scroller.cancel();
        scroller = ValueAnimator.ofInt(getScrollX(), target);
        scroller.setDuration(460);
        scroller.setInterpolator(new android.view.animation.PathInterpolator(0.16f, 1f, 0.3f, 1f));
        scroller.addUpdateListener(a -> scrollTo((int) a.getAnimatedValue(), 0));
        scroller.start();
    }

    @Override
    protected void dispatchDraw(Canvas canvas) {
        if (horizontal) {
            // Clip sideways only: cards leave at the edges, while focus scale, glow and the floor
            // reflection may overflow above and below.
            canvas.save();
            if (look.kind.equals("shard") && !tiles.isEmpty()) canvas.clipPath(shardWindow(tiles.get(0)));
            else canvas.clipRect(getScrollX(), -getHeight(), getScrollX() + getWidth(), getHeight() * 2f);
            super.dispatchDraw(canvas);
            canvas.restore();
        } else if (scrolls) {
            // Clip vertically only, so focus scaling may overflow sideways but rows outside stay hidden.
            canvas.save();
            float bleed = rowGap / 2f;
            canvas.clipRect(-getWidth(), getScrollY() - bleed, getWidth() * 2f, getScrollY() + getHeight() + bleed);
            super.dispatchDraw(canvas);
            canvas.restore();
        } else {
            super.dispatchDraw(canvas);
        }
    }

    private final android.graphics.Path window = new android.graphics.Path();

    /**
     * Shard carousel: the left edge of the visible window leans like the cards (and back like their
     * reflections), so a card scrolled half out is cut along its own slant instead of a vertical line.
     */
    private android.graphics.Path shardWindow(View first) {
        float sx = getScrollX() - spacing / 2f, H = getHeight();
        float t = first.getTop(), ch = first.getHeight() * AppTileView.SHARD_CARD;
        float slant = AppTileView.shardSlant(first.getWidth(), ch), lean = ch > 0 ? slant / ch : 0;
        float foot = t + ch;
        window.rewind();
        window.moveTo(sx - lean * (H + t), -H);
        window.lineTo(getScrollX() + getWidth(), -H);
        window.lineTo(getScrollX() + getWidth(), 2 * H);
        window.lineTo(sx + slant - lean * (2 * H - foot), 2 * H);
        window.lineTo(sx + slant, foot);
        window.close();
        return window;
    }

    @Override
    protected int computeHorizontalScrollRange() {
        return horizontal ? Math.round(Math.max(contentW + endPadding, getWidth())) : super.computeHorizontalScrollRange();
    }

    @Override
    protected int computeHorizontalScrollExtent() {
        return horizontal ? getWidth() : super.computeHorizontalScrollExtent();
    }

    @Override
    protected int computeHorizontalScrollOffset() {
        return horizontal ? getScrollX() : super.computeHorizontalScrollOffset();
    }

    @Override
    protected float getLeftFadingEdgeStrength() {
        return horizontal && getScrollX() > 0 ? 1f : 0f;
    }

    @Override
    protected float getRightFadingEdgeStrength() {
        return horizontal && getScrollX() + getWidth() < contentW - 1 ? 1f : 0f;
    }

    @Override
    protected int computeVerticalScrollRange() {
        return scrolls ? Math.round(Math.max(contentH, getHeight())) : super.computeVerticalScrollRange();
    }

    @Override
    protected int computeVerticalScrollExtent() {
        return scrolls ? getHeight() : super.computeVerticalScrollExtent();
    }

    @Override
    protected int computeVerticalScrollOffset() {
        return scrolls ? getScrollY() : super.computeVerticalScrollOffset();
    }

    @Override
    protected float getTopFadingEdgeStrength() {
        return scrolls && getScrollY() > 0 ? 1f : 0f;
    }

    @Override
    protected float getBottomFadingEdgeStrength() {
        return scrolls && getScrollY() + getHeight() < contentH - 1 ? 1f : 0f;
    }

    @Override
    protected void onDetachedFromWindow() {
        if (scroller != null) scroller.cancel();
        super.onDetachedFromWindow();
    }
}
