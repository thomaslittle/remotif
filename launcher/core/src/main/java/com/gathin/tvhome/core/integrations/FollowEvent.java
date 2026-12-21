package com.gathin.tvhome.core.integrations;

public record FollowEvent(String id, String userId, String displayName, long followedAt) {}
