package com.gathin.tvhome.core.integrations;

import com.google.gson.annotations.SerializedName;

public enum AuthMethod {
    @SerializedName("device_code") DEVICE_CODE;
    @Override public String toString() { return wireName(); }
    public String wireName() { return name().toLowerCase(java.util.Locale.ROOT); }
}
