package com.gathin.tvhome.core.integrations;

import com.google.gson.annotations.SerializedName;

public enum RuntimeOwner {
    @SerializedName("tv") TV,
    @SerializedName("desktop") DESKTOP;
    @Override public String toString() { return wireName(); }
    public String wireName() { return name().toLowerCase(java.util.Locale.ROOT); }
}
