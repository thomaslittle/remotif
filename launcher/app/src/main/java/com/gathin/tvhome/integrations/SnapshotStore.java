package com.gathin.tvhome.integrations;

import com.gathin.tvhome.core.integrations.*;
import java.util.*;
import java.util.function.Function;

/** Bounded, in-memory sanitized data only. No authority is persisted here.
 * The trusted native host supplies current grants; no bridge/model may supply that function.
 * All reads (including local widgets) pass through the existing disclosure policy.
 */
public final class SnapshotStore {
    public static final int MAX_ACCOUNTS = 16;
    private final IntegrationRuntime.Clock clock;
    // Separate clock reads and ordinary scheduling drift need a small tolerance.
    private static final long CLOCK_DRIFT_TOLERANCE_MS = 1_000;
    private long lastWall, lastMonotonic;
    private final Function<ProviderAdapter.AccountId, SourceGrants> grants;
    private final Map<ProviderAdapter.AccountId, Account> accounts = new HashMap<>();
    private static final class Account {
        Set<SourceId> capabilities;
        final Set<SourceId> needsReconciliation=EnumSet.noneOf(SourceId.class);
        final Map<SourceId, Entry> snapshots = new EnumMap<>(SourceId.class);
        Account(Set<SourceId> capabilities) { this.capabilities = Set.copyOf(capabilities); needsReconciliation.addAll(capabilities); }
    }
    private record Entry(SourceSnapshot snapshot, long received, boolean invalidated) {}

    public SnapshotStore(IntegrationRuntime.Clock clock, Function<ProviderAdapter.AccountId, SourceGrants> grants) {
        this.clock = Objects.requireNonNull(clock); lastWall=clock.wallMillis(); lastMonotonic=clock.monotonicMillis(); this.grants = Objects.requireNonNull(grants);
    }
    synchronized boolean configure(ProviderAdapter.AccountId id, Set<SourceId> capabilities) {
        if (!accounts.containsKey(id) && accounts.size() >= MAX_ACCOUNTS) return false;
        Account a = accounts.computeIfAbsent(id, ignored -> new Account(capabilities));
        for (SourceId source:capabilities) if (!a.capabilities.contains(source)) a.needsReconciliation.add(source);
        a.needsReconciliation.retainAll(capabilities);
        a.capabilities = Set.copyOf(capabilities);
        a.snapshots.keySet().retainAll(capabilities);
        return true;
    }
    synchronized void remove(ProviderAdapter.AccountId id) { accounts.remove(id); }
    synchronized void mark(ProviderAdapter.AccountId id, Status status) {
        Account a = accounts.get(id); if (a == null) return;
        a.needsReconciliation.addAll(a.capabilities);
        a.snapshots.replaceAll((source, entry) -> new Entry(withStatus(entry.snapshot, status), entry.received, true));
    }
    synchronized IntegrationResult<ProviderAdapter.Done> publish(ProviderAdapter.AccountId id, SourceSnapshot s, boolean reconciliation) {
        checkClock();
        try { IntegrationJson.validate(s); } catch (RuntimeException e) { return IntegrationResult.fail(IntegrationError.INVALID_DATA); }
        Account a = accounts.get(id);
        if (a == null || !s.provider().equals(id.provider()) || !s.accountId().equals(id.accountId())
                || !a.capabilities.contains(s.sourceId())) return IntegrationResult.fail(IntegrationError.NOT_AUTHORIZED);
        if (!reconciliation && a.needsReconciliation.contains(s.sourceId())) return IntegrationResult.fail(IntegrationError.STALE_REVISION);
        Entry old = a.snapshots.get(s.sourceId());
        if (old != null && (s.revision() <= old.snapshot.revision() || s.observedAt() < old.snapshot.observedAt()))
            return IntegrationResult.fail(IntegrationError.STALE_REVISION);
        if (s.fetchedAt() > clock.wallMillis()) return IntegrationResult.fail(IntegrationError.INVALID_DATA);
        a.snapshots.put(s.sourceId(), new Entry(s, clock.monotonicMillis(), false));
        if (reconciliation && s.status()==Status.READY) a.needsReconciliation.remove(s.sourceId());
        return IntegrationResult.ok(ProviderAdapter.Done.DONE);
    }
    public synchronized IntegrationResult<SourceSnapshot> read(SourceBinding binding, Audience audience) {
        try {
            checkClock();
            IntegrationJson.validate(binding);
            ProviderAdapter.AccountId id = new ProviderAdapter.AccountId(binding.provider(), binding.accountId());
            Account a = accounts.get(id);
            SourceGrants current = grants.apply(id);
            if (a == null || current == null) return IntegrationResult.fail(IntegrationError.NOT_AUTHORIZED);
            // Capabilities confirmed by the provider can only narrow native consent, never enlarge it.
            Set<SourceId> authorized = new HashSet<>(current.authorizedSources());
            authorized.retainAll(a.capabilities);
            SourceGrants effective = new SourceGrants(current.provider(), current.accountId(), current.revision(),
                authorized, current.localSources(), current.mcpSources());
            Entry entry = a.snapshots.get(binding.sourceId());
            SourceSnapshot snapshot = entry == null ? new SourceSnapshot(1, id.provider(), id.accountId(), binding.sourceId(),
                0, 0, 0, 0, Status.UNAVAILABLE, new SourceData(null,null,null,null)) : entry.snapshot;
            if (entry!=null) snapshot=currentSnapshot(a,binding.sourceId(),entry);
            return DisclosurePolicy.read(binding, audience, effective, snapshot);
        } catch (RuntimeException e) { return IntegrationResult.fail(IntegrationError.INVALID_DATA); }
    }
    private void checkClock() {
        long now=clock.wallMillis(), monotonic=clock.monotonicMillis();
        long wallElapsed=now-lastWall, monotonicElapsed=monotonic-lastMonotonic;
        if (wallElapsed<0 || monotonicElapsed<0
                || Math.abs(wallElapsed-monotonicElapsed)>CLOCK_DRIFT_TOLERANCE_MS)
            for (ProviderAdapter.AccountId id:accounts.keySet()) mark(id,Status.STALE);
        lastWall=now; lastMonotonic=monotonic;
    }
    private SourceSnapshot currentSnapshot(Account a, SourceId source, Entry entry) {
        SourceSnapshot snapshot=entry.snapshot;
        if (snapshot.status()==Status.READY) {
            long now=clock.wallMillis(), elapsed=clock.monotonicMillis()-entry.received;
            if (entry.invalidated || now<snapshot.fetchedAt() || now>=snapshot.staleAfter()
                    || elapsed<0 || elapsed>=snapshot.staleAfter()-snapshot.fetchedAt()) {
                a.needsReconciliation.add(source);
                snapshot=withStatus(snapshot,Status.STALE);
                a.snapshots.put(source,new Entry(snapshot,entry.received,true));
            }
        }
        return snapshot;
    }
    synchronized Status health(ProviderAdapter.AccountId id) {
        checkClock();
        Account a=accounts.get(id);
        if (a==null || a.capabilities.isEmpty()) return Status.UNAVAILABLE;
        Status health=Status.READY;
        for (SourceId source:a.capabilities) {
            Entry entry=a.snapshots.get(source);
            if (entry==null) return Status.UNAVAILABLE;
            Status status=currentSnapshot(a,source,entry).status();
            if (status==Status.UNAVAILABLE || status==Status.RECONNECT_REQUIRED) return status;
            if (status!=Status.READY) health=status;
        }
        return health;
    }
    private static SourceSnapshot withStatus(SourceSnapshot s, Status status) {
        return new SourceSnapshot(s.schemaVersion(),s.provider(),s.accountId(),s.sourceId(),s.revision(),
            s.observedAt(),s.fetchedAt(),s.staleAfter(),status,s.data());
    }
}
