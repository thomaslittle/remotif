package com.gathin.tvhome.core.integrations;

public record SourceBinding(int schemaVersion, String provider, String accountId, SourceId sourceId, java.util.Set<String> fields) {
    public SourceBinding {
        fields = fields == null ? null : java.util.Set.copyOf(fields);
    }
}
