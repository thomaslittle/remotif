package com.gathin.tvhome;

import android.view.View;
import android.widget.TextView;

/** Renders the opt-in, static quote card from launcher resource settings. */
final class QuotePanel {
    private final TextView text;
    private final TextView attribution;

    QuotePanel(View card) {
        text = card.findViewById(R.id.quoteText);
        attribution = card.findViewById(R.id.quoteAttribution);
    }

    void show(String quote, String credit) {
        text.setText(quote.trim());
        String author = credit.trim();
        attribution.setText(author);
        attribution.setVisibility(author.isEmpty() ? View.GONE : View.VISIBLE);
    }
}
