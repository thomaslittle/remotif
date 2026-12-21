package com.gathin.tvhome.design.shader;

/**
 * Pure viewport math for every shader pass. The regression this locks: a pass must never assume
 * its own design size when it writes to a window surface the framework may have re-created at a
 * different size. The final composite and the direct blob path always cover the real EGL
 * destination; internal passes use their own target size.
 */
public final class ShaderViewport {
    private ShaderViewport() {}

    public static int[] fullBleed(int destinationWidth, int destinationHeight) {
        return new int[]{0, 0, Math.max(1, destinationWidth), Math.max(1, destinationHeight)};
    }

    public static int[] target(int width, int height) {
        return new int[]{0, 0, Math.max(1, width), Math.max(1, height)};
    }
}
