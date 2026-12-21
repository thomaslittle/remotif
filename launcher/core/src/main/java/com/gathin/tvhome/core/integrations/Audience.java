package com.gathin.tvhome.core.integrations;

import com.google.gson.annotations.SerializedName;

public enum Audience {
    @SerializedName("local_widget") LOCAL_WIDGET,
    @SerializedName("mcp") MCP;
    @Override public String toString() { return wireName(); }
    public String wireName() { return name().toLowerCase(java.util.Locale.ROOT); }
}
