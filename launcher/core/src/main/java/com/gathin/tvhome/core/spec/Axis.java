package com.gathin.tvhome.core.spec;

public enum Axis {
    HORIZONTAL("horizontal"),
    VERTICAL("vertical");

    private final String wire;

    Axis(String wire) {
        this.wire = wire;
    }

    public String wire() {
        return wire;
    }

    public static Axis fromWire(String wire) {
        for (Axis axis : values()) {
            if (axis.wire.equals(wire)) {
                return axis;
            }
        }
        throw new IllegalArgumentException("unknown axis: " + wire);
    }
}
