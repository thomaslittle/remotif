package com.gathin.tvhome.core.integrations;

public record SourceData(Long count, java.util.List<Follower> followers, java.util.List<Goal> goals, java.util.List<FollowEvent> events) {
    public SourceData {
        followers = followers == null ? null : java.util.List.copyOf(followers);
        goals = goals == null ? null : java.util.List.copyOf(goals);
        events = events == null ? null : java.util.List.copyOf(events);
    }

    public static SourceData count(Long value) { return new SourceData(value, null, null, null); }
}
