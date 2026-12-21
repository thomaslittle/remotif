package com.gathin.tvhome;

import android.content.Context;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.util.TypedValue;
import android.view.LayoutInflater;
import android.view.View;
import android.view.ViewGroup;
import android.widget.LinearLayout;
import android.widget.TextView;

import com.gathin.tvhome.core.home.HomeLayout;
import java.util.List;

/** Native static cards; all measurement happens inside the normal Android measure pass. */
final class LiveCards extends ViewGroup {
    private final int gap, cardWidth;
    private int availableHeight = Integer.MAX_VALUE;
    private boolean columns;

    LiveCards(Context context) {
        super(context);
        float density = getResources().getDisplayMetrics().density;
        gap = Math.round(12 * density);
        cardWidth = Math.round(364 * density);
        setVisibility(GONE);
    }

    boolean usesColumns() { return columns; }

    void fit(int height) {
        int next = Math.max(1, height);
        if (next != availableHeight) {
            availableHeight = next;
            requestLayout();
        }
    }

    void show(List<HomeLayout.Card> cards) {
        removeAllViews();
        columns = false;
        if (cards != null) for (HomeLayout.Card item : cards) {
            LinearLayout card = (LinearLayout) LayoutInflater.from(getContext())
                    .inflate(R.layout.card_quote, this, false);
            card.setTag(item.id);
            TextView title = card.findViewById(R.id.quoteAttribution);
            TextView body = card.findViewById(R.id.quoteText);
            card.removeView(title);
            card.addView(title, 0);
            title.setSingleLine(false);
            title.setMaxLines(Integer.MAX_VALUE);
            title.setEllipsize(null);
            title.setText(item.title);
            title.setVisibility(item.title.isEmpty() ? GONE : VISIBLE);
            LinearLayout.LayoutParams titleParams = (LinearLayout.LayoutParams) title.getLayoutParams();
            titleParams.topMargin = 0;
            titleParams.bottomMargin = gap / 2;
            title.setLayoutParams(titleParams);
            body.setMaxLines(Integer.MAX_VALUE);
            body.setEllipsize(null);
            body.setText(item.text);
            if (item.color != null || item.background != null) {
                int color = item.color != null ? Color.parseColor(item.color)
                        : contrastingText(Color.parseColor(item.background));
                title.setTextColor(color);
                body.setTextColor(color);
            }
            if (item.background != null) {
                GradientDrawable background = new GradientDrawable();
                background.setColor(Color.parseColor(item.background));
                background.setCornerRadius(getResources().getDimension(R.dimen.theme_radius_panel));
                background.setStroke(Math.max(1, gap / 12), 0x26FFFFFF);
                card.setBackground(background);
            }
            addView(card, new LayoutParams(cardWidth, LayoutParams.WRAP_CONTENT));
        }
        setVisibility(getChildCount() == 0 ? GONE : VISIBLE);
    }

    @Override
    protected void onMeasure(int widthSpec, int heightSpec) {
        int width = MeasureSpec.getSize(widthSpec);
        int heightLimit = Math.min(availableHeight, MeasureSpec.getMode(heightSpec) == MeasureSpec.UNSPECIFIED
                ? Integer.MAX_VALUE : MeasureSpec.getSize(heightSpec));
        int preferredWidth = Math.min(width, cardWidth);
        int stacked = measureCards(preferredWidth, 18, false);
        columns = getChildCount() > 1 && stacked > heightLimit;
        int itemWidth = columns ? Math.max(1, (width - gap * (getChildCount() - 1)) / getChildCount())
                : preferredWidth;
        int needed = measureCards(itemWidth, 18, columns);
        // Retain the quote's 18sp whenever possible; bounded adjustment keeps long cards fully visible.
        for (int size = 17; needed > heightLimit && size >= 12; size--) {
            needed = measureCards(itemWidth, size, columns);
        }
        setMeasuredDimension(resolveSize(width, widthSpec), resolveSize(needed, heightSpec));
    }

    private int measureCards(int width, int bodySize, boolean row) {
        int height = 0;
        for (int i = 0; i < getChildCount(); i++) {
            View card = getChildAt(i);
            TextView body = card.findViewById(R.id.quoteText);
            body.setTextSize(TypedValue.COMPLEX_UNIT_SP, bodySize);
            card.measure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY),
                    MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED));
            height = row ? Math.max(height, card.getMeasuredHeight())
                    : height + card.getMeasuredHeight() + (i == 0 ? 0 : gap);
        }
        return height;
    }

    @Override
    protected void onLayout(boolean changed, int left, int top, int right, int bottom) {
        int x = columns ? 0 : getWidth() - Math.min(getWidth(), cardWidth);
        int y = 0;
        for (int i = 0; i < getChildCount(); i++) {
            View card = getChildAt(i);
            card.layout(x, y, x + card.getMeasuredWidth(), y + card.getMeasuredHeight());
            if (columns) x += card.getMeasuredWidth() + gap;
            else y += card.getMeasuredHeight() + gap;
        }
    }

    private static int contrastingText(int background) {
        double luminance = 0.2126 * linear(Color.red(background))
                + 0.7152 * linear(Color.green(background)) + 0.0722 * linear(Color.blue(background));
        return luminance > 0.179 ? Color.BLACK : Color.WHITE;
    }

    private static double linear(int channel) {
        double value = channel / 255.0;
        return value <= 0.04045 ? value / 12.92 : Math.pow((value + 0.055) / 1.055, 2.4);
    }
}
