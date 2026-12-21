package com.gathin.tvhome.core.integrations;

public record SourceSnapshot(int schemaVersion, String provider, String accountId, SourceId sourceId, long revision, long observedAt, long fetchedAt, long staleAfter, Status status, SourceData data) {}
