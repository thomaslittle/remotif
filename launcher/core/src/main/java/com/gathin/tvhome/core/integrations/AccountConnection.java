package com.gathin.tvhome.core.integrations;

public record AccountConnection(String provider, String accountId, String displayIdentity, java.util.Set<SourceId> grantedCapabilities, Status health, long connectedAt, long updatedAt) {
    public AccountConnection {
        grantedCapabilities = grantedCapabilities == null ? null : java.util.Set.copyOf(grantedCapabilities);
    }
}
