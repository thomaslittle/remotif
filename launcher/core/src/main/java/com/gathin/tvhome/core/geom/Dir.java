package com.gathin.tvhome.core.geom;

import com.google.gson.annotations.SerializedName;

public enum Dir {
    @SerializedName("left") LEFT("left"),
    @SerializedName("right") RIGHT("right"),
    @SerializedName("up") UP("up"),
    @SerializedName("down") DOWN("down");

    private final String wire;

    Dir(String wire) {
        this.wire = wire;
    }

    public String wire() {
        return wire;
    }

    public static Dir fromWire(String wire) {
        for (Dir dir : values()) {
            if (dir.wire.equals(wire)) {
                return dir;
            }
        }
        throw new IllegalArgumentException("unknown direction: " + wire);
    }
}
