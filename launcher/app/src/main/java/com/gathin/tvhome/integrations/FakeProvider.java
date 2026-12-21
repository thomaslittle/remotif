package com.gathin.tvhome.integrations;

import com.gathin.tvhome.core.integrations.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.function.*;

/** Explicit simulator only; never performs network I/O, obtains credentials, or grants disclosure.
 * An injected executor lets a host demonstrate the same asynchronous adapter boundary.
 */
public class FakeProvider implements ProviderAdapter {
    private final IntegrationRuntime.Clock clock;
    private final Executor executor;
    private final String demoAccount;
    private long revision;
    private final Map<AccountId,Set<SourceId>> capabilities=new HashMap<>();
    public FakeProvider(IntegrationRuntime.Clock clock, Executor executor, String demoAccount) {
        this.clock = Objects.requireNonNull(clock); this.executor = Objects.requireNonNull(executor);
        this.demoAccount = Objects.requireNonNull(demoAccount);
    }
    private <T> CompletionStage<IntegrationResult<T>> result(Supplier<T> action) {
        return CompletableFuture.supplyAsync(() -> IntegrationResult.ok(action.get()), executor);
    }
    private AccountConnection account(AccountId id, Set<SourceId> sources) {
        return new AccountConnection(id.provider(),id.accountId(),"Simulated account",sources,Status.READY,
            clock.wallMillis(),clock.wallMillis());
    }
    public CompletionStage<IntegrationResult<AccountConnection>> authorize(ConnectRequest r) {
        return result(() -> {
            AccountId id=new AccountId(r.provider(),demoAccount);
            synchronized (this) { capabilities.put(id,r.capabilities()); }
            return account(id,r.capabilities());
        });
    }
    public CompletionStage<IntegrationResult<Done>> cancel(String attemptId) { return result(() -> Done.DONE); }
    public CompletionStage<IntegrationResult<AccountConnection>> validate(AccountId id) {
        return result(() -> {
            Set<SourceId> sources;
            synchronized (this) { sources=capabilities.getOrDefault(id,Set.of(SourceId.FOLLOWER_COUNT)); }
            return account(id,sources);
        });
    }
    public CompletionStage<IntegrationResult<AccountConnection>> refresh(AccountId id) { return validate(id); }
    public CompletionStage<IntegrationResult<SourceSnapshot>> fetchSnapshot(SourceBinding b) {
        return result(() -> {
            long next; synchronized (this) { next = ++revision; }
            SourceData data = switch (b.sourceId()) {
                case FOLLOWER_COUNT -> SourceData.count(0L);
                case RECENT_FOLLOWERS -> new SourceData(null,List.of(),null,null);
                case CREATOR_GOALS -> new SourceData(null,null,List.of(),null);
                case FOLLOW_ALERTS -> new SourceData(null,null,null,List.of());
            };
            long now = clock.wallMillis();
            return new SourceSnapshot(1,b.provider(),b.accountId(),b.sourceId(),next,now,now,
                now + (b.sourceId() == SourceId.CREATOR_GOALS ? 300_000 : 60_000), Status.READY,data);
        });
    }
    public CompletionStage<IntegrationResult<Subscription>> subscribe(AccountId id, Set<SourceId> sources,
            Consumer<IntegrationResult<SourceSnapshot>> listener) { return result(() -> () -> {}); }
    public CompletionStage<IntegrationResult<Done>> unsubscribe(AccountId id) { return result(() -> Done.DONE); }
    public CompletionStage<IntegrationResult<Done>> disconnect(AccountId id) {
        synchronized (this) { capabilities.remove(id); }
        return result(() -> Done.DONE);
    }
}
