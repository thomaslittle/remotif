package com.gathin.tvhome.design;

/** Resolved fonts and colors of one detail window: the design's window tokens over the widget's own style. */
public final class DetailLook {
    public final DesignContext.Font title, label, number, body;
    public final int text, muted, accent, panel, border, tagColor, tagInk;
    /** Transition flash color, 0 for none. */
    public final int flash;
    /** Device pixels per canvas unit. */
    public final float unit;

    DetailLook(DesignContext.Font title, DesignContext.Font label, DesignContext.Font number, DesignContext.Font body,
               int text, int muted, int accent, int panel, int border, int tagColor, int tagInk, int flash, float unit) {
        this.title = title;
        this.label = label;
        this.number = number;
        this.body = body;
        this.text = text;
        this.muted = muted;
        this.accent = accent;
        this.panel = panel;
        this.border = border;
        this.tagColor = tagColor;
        this.tagInk = tagInk;
        this.flash = flash;
        this.unit = unit;
    }
}
