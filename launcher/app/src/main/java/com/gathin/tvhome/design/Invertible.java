package com.gathin.tvhome.design;

/**
 * A custom-drawn tile that renders the {@code invert}/{@code fill} focus effects itself.
 * {@code 0} is the normal look, {@code 1} fully inverted (or filled). The host animates it in
 * {@link DesignContext#attachFocus}; views with public {@code setInvert(float)} /
 * {@code getInvert()} methods are driven the same way without implementing this interface.
 */
public interface Invertible {
    void setInvert(float amount);

    float getInvert();
}
