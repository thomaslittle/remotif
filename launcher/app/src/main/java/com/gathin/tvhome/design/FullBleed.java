package com.gathin.tvhome.design;

/** Content that fills the whole shaped detail window instead of the padded body. */
public interface FullBleed {
    /** The authored window shape, applied to the content before it draws. */
    void setWindowShape(String shape, float slant, float radius);
}
