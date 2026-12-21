package com.gathin.tvhome.core.integrations;

public record SourceGrants(String provider, String accountId, long revision, java.util.Set<SourceId> authorizedSources, java.util.Map<SourceId, java.util.Set<String>> localSources, java.util.Map<SourceId, java.util.Set<String>> mcpSources) {
    public SourceGrants {
        authorizedSources = authorizedSources == null ? null : java.util.Set.copyOf(authorizedSources);
        localSources = localSources == null ? null : localSources.entrySet().stream().collect(java.util.stream.Collectors.toUnmodifiableMap(java.util.Map.Entry::getKey, e -> java.util.Set.copyOf(e.getValue())));
        mcpSources = mcpSources == null ? null : mcpSources.entrySet().stream().collect(java.util.stream.Collectors.toUnmodifiableMap(java.util.Map.Entry::getKey, e -> java.util.Set.copyOf(e.getValue())));
    }
}
