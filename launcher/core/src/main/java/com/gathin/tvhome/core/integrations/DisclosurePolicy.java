package com.gathin.tvhome.core.integrations;

import java.util.Set;

/** Pure projection only. Grants must come from the current trusted TV store, never from a caller. */
public final class DisclosurePolicy {
    private DisclosurePolicy() {}
    /** Public/model reads default to the stricter MCP audience. */
    public static IntegrationResult<SourceSnapshot> read(SourceBinding binding, SourceGrants grants, SourceSnapshot snapshot) {
        return read(binding, Audience.MCP, grants, snapshot);
    }
    public static IntegrationResult<SourceSnapshot> read(SourceBinding b, Audience audience, SourceGrants g, SourceSnapshot s) {
        try {
            IntegrationJson.validate(b); IntegrationJson.validate(g); IntegrationJson.validate(s);
            if (audience == null || !b.provider().equals(g.provider()) || !b.provider().equals(s.provider())
                || !b.accountId().equals(g.accountId()) || !b.accountId().equals(s.accountId())
                || b.sourceId() != s.sourceId() || !g.authorizedSources().contains(b.sourceId()) || b.fields().isEmpty())
                return IntegrationResult.fail(IntegrationError.NOT_AUTHORIZED);
            Set<String> fields = (audience == Audience.MCP ? g.mcpSources() : g.localSources()).get(b.sourceId());
            if (fields == null || !fields.containsAll(b.fields())) return IntegrationResult.fail(IntegrationError.NOT_AUTHORIZED);
            SourceData d = s.data();
            SourceData projected = new SourceData(b.fields().contains("count") ? d.count() : null,
                b.fields().contains("followers") ? d.followers() : null,
                b.fields().contains("goals") ? d.goals() : null,
                b.fields().contains("events") ? d.events() : null);
            return IntegrationResult.ok(new SourceSnapshot(s.schemaVersion(), s.provider(), s.accountId(), s.sourceId(),
                s.revision(), s.observedAt(), s.fetchedAt(), s.staleAfter(), s.status(), projected));
        } catch (RuntimeException e) { return IntegrationResult.fail(IntegrationError.INVALID_DATA); }
    }
}
