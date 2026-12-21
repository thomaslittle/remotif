package com.gathin.tvhome.core.spec;

public enum PropertyKind {
    BOOL("bool"),
    INT("int"),
    DOUBLE("double"),
    STR("str"),
    ENUM("enum"),
    COLOR_TOKEN("colorToken"),
    FONT_TOKEN("fontToken"),
    ID_LIST("idList"),
    STR_LIST("strList");

    private final String wire;

    PropertyKind(String wire) {
        this.wire = wire;
    }

    public String wire() {
        return wire;
    }

    public static PropertyKind fromWire(String wire) {
        for (PropertyKind kind : values()) {
            if (kind.wire.equals(wire)) {
                return kind;
            }
        }
        throw new IllegalArgumentException("unknown property kind: " + wire);
    }
}
