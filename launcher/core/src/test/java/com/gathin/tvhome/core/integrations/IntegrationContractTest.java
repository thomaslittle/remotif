package com.gathin.tvhome.core.integrations;

import com.google.gson.*;
import org.junit.jupiter.api.Test;
import java.nio.file.*;
import java.util.*;
import static org.junit.jupiter.api.Assertions.*;

class IntegrationContractTest {
    private String fixture(String name) throws Exception {
        return Files.readString(Path.of("../../schema/fixtures/integrations/" + name + ".json"));
    }
    private SourceSnapshot snapshot(String name) throws Exception { return IntegrationJson.parseSnapshot(fixture(name)); }
    private SourceBinding binding(String account, Set<String> fields) {
        return new SourceBinding(1, "twitch", account, SourceId.FOLLOWER_COUNT, fields);
    }
    private SourceGrants grants(Set<SourceId> authorized, Map<SourceId, Set<String>> local, Map<SourceId, Set<String>> mcp) {
        return new SourceGrants("twitch", "synthetic-account", 2, authorized, local, mcp);
    }
    private void invalid(String json) {
        assertEquals(IntegrationError.INVALID_DATA, assertThrows(IntegrationException.class,
            () -> IntegrationJson.parseSnapshot(json)).error());
    }
    @Test void schemaMatchesRuntime() throws Exception {
        assertEquals(JsonParser.parseString(Files.readString(Path.of("../../schema/integrations/v1.json"))), IntegrationJson.schema());
    }
    @Test void sharedFixtures() throws Exception {
        SourceSnapshot zero = snapshot("count-zero");
        assertEquals(0L, zero.data().count());
        assertEquals(zero, IntegrationJson.parseSnapshot(IntegrationJson.toJson(zero)));
        assertNull(snapshot("count-missing").data().count());
        assertNull(snapshot("count-null").data().count());
        assertEquals(Status.READY, snapshot("goals-empty").status());
        assertTrue(snapshot("goals-empty").data().goals().isEmpty());
        snapshot("followers"); snapshot("alerts"); snapshot("goals");
        for (String name : List.of("invalid-version", "invalid-secret", "invalid-text", "invalid-source-data", "invalid-entries", "invalid-null-list", "invalid-wrong-source-null", "invalid-format", "invalid-new-format", "invalid-display-length")) invalid(fixture(name));
    }
    @Test void boundedInertTextAndWire() throws Exception {
        assertEquals("hi<script>literal</script>", IntegrationJson.sanitizeDisplay("hi\n<script>literal</script>"));
        assertEquals(256, IntegrationJson.sanitizeDisplay("😀".repeat(257)).codePointCount(0, 512));
        String json = fixture("count-zero");
        invalid(" ".repeat(32769) + json);
        invalid(json.replace("\"count\": 0", "\"count\": -1"));
        invalid(json.replace("\"count\": 0", "\"count\": 1.5"));
        invalid(json.replace("\"count\": 0", "\"count\": 9007199254740992"));
        invalid(json.replace("\"count\": 0", "\"count\": 0, \"count\": 1"));
        invalid(json.replace("\"count\": 0", "\"count\": 0, \"refresh_token\": \"secret\""));
        invalid(json.replace("\"count\": 0", "\"count\": 1.0"));
        String serialized = IntegrationJson.toJson(snapshot("followers"));
        assertFalse(serialized.contains("token")); assertFalse(serialized.contains("device_code"));
    }
    @Test void nearLimitMarkupRoundTripsWithoutHtmlExpansion() throws Exception {
        SourceSnapshot source = snapshot("followers-markup-near-limit");
        String serialized = IntegrationJson.toJson(source);
        assertTrue(serialized.getBytes(java.nio.charset.StandardCharsets.UTF_8).length <= IntegrationJson.MAX_BYTES);
        assertTrue(serialized.contains("<".repeat(256)));
        assertFalse(serialized.contains("\\u003c"));
        assertEquals(source, IntegrationJson.parseSnapshot(serialized));
        var larger = source.data().followers().stream().map(f -> new Follower(f.userId(), "😀".repeat(256), f.followedAt())).toList();
        var oversized = new SourceSnapshot(source.schemaVersion(), source.provider(), source.accountId(), source.sourceId(),
            source.revision(), source.observedAt(), source.fetchedAt(), source.staleAfter(), source.status(),
            new SourceData(null, larger, null, null));
        assertEquals(IntegrationError.INVALID_DATA, assertThrows(IntegrationException.class, () -> IntegrationJson.toJson(oversized)).error());
    }
    @Test void nearLimitMarkupRemainsReadableWithExplicitGrant() throws Exception {
        SourceSnapshot source = snapshot("followers-markup-near-limit");
        var fields = Set.of("followers");
        var binding = new SourceBinding(1, "twitch", "synthetic-account", SourceId.RECENT_FOLLOWERS, fields);
        var grants = grants(Set.of(SourceId.RECENT_FOLLOWERS), Map.of(), Map.of(SourceId.RECENT_FOLLOWERS, fields));
        var result = DisclosurePolicy.read(binding, grants, source);
        assertTrue(result.isOk(), () -> String.valueOf(result.error()));
        assertEquals(source, result.value());
        assertEquals("<".repeat(256), result.value().data().followers().get(0).displayName());
    }
    @Test void grantsAreAccountSourceAudienceAndFieldBound() throws Exception {
        var snapshot = snapshot("count-zero");
        var allowed = Map.of(SourceId.FOLLOWER_COUNT, Set.of("count"));
        var localOnly = grants(Set.of(SourceId.FOLLOWER_COUNT), allowed, Map.of());
        assertEquals(IntegrationError.NOT_AUTHORIZED, DisclosurePolicy.read(binding("synthetic-account", Set.of("count")), localOnly, snapshot).error());
        var local = DisclosurePolicy.read(binding("synthetic-account", Set.of("count")), Audience.LOCAL_WIDGET, localOnly, snapshot);
        assertTrue(local.isOk()); assertEquals(0L, local.value().data().count());
        assertEquals(IntegrationError.NOT_AUTHORIZED, DisclosurePolicy.read(binding("synthetic-account", Set.of("count")),
            grants(Set.of(SourceId.FOLLOWER_COUNT), allowed, Map.of(SourceId.FOLLOWER_COUNT, Set.of())), snapshot).error());
        var sourceMismatch = new SourceBinding(1, "twitch", "synthetic-account", SourceId.RECENT_FOLLOWERS, Set.of("followers"));
        assertEquals(IntegrationError.NOT_AUTHORIZED, DisclosurePolicy.read(sourceMismatch,
            grants(Set.of(SourceId.RECENT_FOLLOWERS), Map.of(), Map.of(SourceId.RECENT_FOLLOWERS, Set.of("followers"))), snapshot).error());
        var both = grants(Set.of(SourceId.FOLLOWER_COUNT), allowed, allowed);
        assertTrue(DisclosurePolicy.read(binding("synthetic-account", Set.of("count")), both, snapshot).isOk());
        assertEquals(IntegrationError.NOT_AUTHORIZED, DisclosurePolicy.read(binding("other-account", Set.of("count")), both, snapshot).error());
        assertEquals(IntegrationError.INVALID_DATA, DisclosurePolicy.read(binding("synthetic-account", Set.of("followers")), both, snapshot).error());
        assertEquals(IntegrationError.NOT_AUTHORIZED, DisclosurePolicy.read(binding("synthetic-account", Set.of("count")), grants(Set.of(), allowed, allowed), snapshot).error());
        assertEquals(IntegrationError.INVALID_DATA, DisclosurePolicy.read(binding("synthetic-account", Set.of()), both, snapshot).error());
    }
    @Test void metadataContractsRejectSecretsAndUnknownFields() {
        assertThrows(IntegrationException.class, () -> IntegrationJson.parse("{\"access_token\":\"secret\"}", AccountConnection.class));
        assertEquals(Set.of("channel:read:goals"), IntegrationJson.twitchDescriptor().capabilityScopes().get(SourceId.CREATOR_GOALS));
        assertTrue(IntegrationJson.twitchDescriptor().capabilityScopes().get(SourceId.FOLLOWER_COUNT).isEmpty());
        assertEquals(IntegrationJson.twitchDescriptor(), IntegrationJson.parse(IntegrationJson.toJson(IntegrationJson.twitchDescriptor()), ProviderDescriptor.class));
        for (IntegrationError error : IntegrationError.values()) assertFalse(error.wireName().contains(" "));
    }
}
