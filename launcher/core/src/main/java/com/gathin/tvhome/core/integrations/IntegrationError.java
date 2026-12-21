package com.gathin.tvhome.core.integrations;

import com.google.gson.annotations.SerializedName;

public enum IntegrationError {
    @SerializedName("setup_required") SETUP_REQUIRED,
    @SerializedName("not_authorized") NOT_AUTHORIZED,
    @SerializedName("stale_revision") STALE_REVISION,
    @SerializedName("wrong_target") WRONG_TARGET,
    @SerializedName("expired") EXPIRED,
    @SerializedName("cancelled") CANCELLED,
    @SerializedName("reconnect_required") RECONNECT_REQUIRED,
    @SerializedName("unavailable") UNAVAILABLE,
    @SerializedName("invalid_data") INVALID_DATA;
    @Override public String toString() { return wireName(); }
    public String wireName() { return name().toLowerCase(java.util.Locale.ROOT); }
}
