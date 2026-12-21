package com.gathin.tvhome.core.integrations;

import com.google.gson.annotations.SerializedName;

public enum SourceId {
    @SerializedName("follower_count") FOLLOWER_COUNT,
    @SerializedName("recent_followers") RECENT_FOLLOWERS,
    @SerializedName("creator_goals") CREATOR_GOALS,
    @SerializedName("follow_alerts") FOLLOW_ALERTS;
    @Override public String toString() { return wireName(); }
    public String wireName() { return name().toLowerCase(java.util.Locale.ROOT); }
}
