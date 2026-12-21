package com.gathin.tvhome.core.integrations;

import com.google.gson.annotations.SerializedName;

public enum Status {
    @SerializedName("pending") PENDING,
    @SerializedName("ready") READY,
    @SerializedName("stale") STALE,
    @SerializedName("unavailable") UNAVAILABLE,
    @SerializedName("reconnect_required") RECONNECT_REQUIRED;
    @Override public String toString() { return wireName(); }
    public String wireName() { return name().toLowerCase(java.util.Locale.ROOT); }
}
