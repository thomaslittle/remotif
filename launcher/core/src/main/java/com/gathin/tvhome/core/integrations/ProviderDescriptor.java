package com.gathin.tvhome.core.integrations;

public record ProviderDescriptor(String provider, String displayName, RuntimeOwner runtimeOwner, AuthMethod authMethod, java.util.Map<SourceId, java.util.Set<String>> capabilityScopes, java.util.Map<SourceId, Integer> sourceSchemas) {
    public ProviderDescriptor {
        capabilityScopes = capabilityScopes == null ? null : capabilityScopes.entrySet().stream().collect(java.util.stream.Collectors.toUnmodifiableMap(java.util.Map.Entry::getKey, e -> java.util.Set.copyOf(e.getValue())));
        sourceSchemas = sourceSchemas == null ? null : java.util.Map.copyOf(sourceSchemas);
    }
}
