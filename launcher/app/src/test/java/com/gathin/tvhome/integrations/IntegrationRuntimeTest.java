package com.gathin.tvhome.integrations;

import com.gathin.tvhome.core.integrations.*;
import org.junit.Test;
import java.util.*;
import java.util.concurrent.*;
import java.util.function.Consumer;
import static org.junit.Assert.*;
import static com.gathin.tvhome.core.integrations.SourceId.*;

public class IntegrationRuntimeTest {
    static class Time implements IntegrationRuntime.Clock {
        long wall = 1_000_000, mono;
        public long wallMillis() { return wall; }
        public long monotonicMillis() { return mono; }
        void advance(long ms) { wall += ms; mono += ms; }
    }
    static class Timer implements IntegrationRuntime.Scheduler {
        Runnable next;
        public IntegrationRuntime.Cancellable schedule(long delay, Runnable task) {
            next = task;
            return () -> { if (next == task) next = null; };
        }
        void fire() { Runnable task = next; next = null; if (task != null) task.run(); }
    }
    static class Provider extends FakeProvider {
        int validates, refreshes, subscribes, closes, disconnects;
        CompletableFuture<IntegrationResult<AccountConnection>> blockedRefresh, blockedAuth;
        CompletableFuture<IntegrationResult<SourceSnapshot>> blockedFetch;
        CompletableFuture<IntegrationResult<ProviderAdapter.Subscription>> blockedSubscription;
        Consumer<IntegrationResult<SourceSnapshot>> callback;
        IntegrationError validateError;
        AccountConnection validationAccount;
        Runnable onClose;
        Provider(Time t) { super(t, Runnable::run, "a"); }
        public CompletionStage<IntegrationResult<AccountConnection>> authorize(ProviderAdapter.ConnectRequest r) {
            return blockedAuth != null ? blockedAuth : super.authorize(r);
        }
        public CompletionStage<IntegrationResult<AccountConnection>> validate(ProviderAdapter.AccountId a) {
            validates++;
            if (validateError!=null) return CompletableFuture.completedFuture(IntegrationResult.fail(validateError));
            return validationAccount==null ? super.validate(a) : CompletableFuture.completedFuture(IntegrationResult.ok(validationAccount));
        }
        public CompletionStage<IntegrationResult<AccountConnection>> refresh(ProviderAdapter.AccountId a) {
            refreshes++;
            return blockedRefresh != null ? blockedRefresh : super.refresh(a);
        }
        public CompletionStage<IntegrationResult<SourceSnapshot>> fetchSnapshot(SourceBinding b) {
            return blockedFetch != null ? blockedFetch : super.fetchSnapshot(b);
        }
        public CompletionStage<IntegrationResult<ProviderAdapter.Subscription>> subscribe(ProviderAdapter.AccountId a,
                Set<SourceId> s, Consumer<IntegrationResult<SourceSnapshot>> cb) {
            subscribes++; callback = cb;
            if (blockedSubscription != null) return blockedSubscription;
            return CompletableFuture.completedFuture(IntegrationResult.ok(() -> {
                closes++; if (onClose!=null) onClose.run();
            }));
        }
        public CompletionStage<IntegrationResult<ProviderAdapter.Done>> disconnect(ProviderAdapter.AccountId a) {
            disconnects++; return super.disconnect(a);
        }
    }
    final Time clock = new Time();
    final Timer timer = new Timer();
    final Provider provider = new Provider(clock);
    final Map<ProviderAdapter.AccountId,SourceGrants> grants = new HashMap<>();
    final SnapshotStore store = new SnapshotStore(clock, grants::get);
    final IntegrationRuntime runtime = new IntegrationRuntime(provider, store, clock, timer, "tv", 1);
    final ProviderAdapter.AccountId a = new ProviderAdapter.AccountId("fake", "a");
    AccountConnection account(String id) { return new AccountConnection("fake", id, "Demo", Set.of(FOLLOWER_COUNT), Status.READY, clock.wall, clock.wall); }
    SourceBinding binding(String id) { return new SourceBinding(1,"fake",id,FOLLOWER_COUNT,Set.of("count")); }
    void allow(String id, boolean mcp) {
        grants.put(new ProviderAdapter.AccountId("fake",id), new SourceGrants("fake",id,1,Set.of(FOLLOWER_COUNT),
            Map.of(FOLLOWER_COUNT,Set.of("count")),mcp ? Map.of(FOLLOWER_COUNT,Set.of("count")) : Map.of()));
    }
    void start() { allow("a",true); runtime.restore(account("a")); runtime.setActive(true); }
    SourceSnapshot snapshot(long revision, long count) { return new SourceSnapshot(1,"fake","a",FOLLOWER_COUNT,revision,
        clock.wall,clock.wall,clock.wall+60_000,Status.READY,SourceData.count(count)); }
    SourceSnapshot read() { return store.read(binding("a"),Audience.MCP).value(); }
    ProviderAdapter.ConnectRequest request() { return new ProviderAdapter.ConnectRequest("try", "fake", Set.of(FOLLOWER_COUNT),"tv",1,clock.wall+60_000); }

    @Test public void overlappingHomeAndDreamShareOneSession() {
        start(); runtime.setActive(true); assertEquals(1,provider.subscribes);
        runtime.setActive(false); assertEquals(0,provider.closes); assertEquals(Status.READY,read().status());
        runtime.setActive(false); assertEquals(1,provider.closes); assertEquals(Status.STALE,read().status());
        runtime.setActive(false); runtime.setActive(true); assertEquals(2,provider.subscribes);
    }
    @Test public void suspensionFencesCallbacksAndResumeWaitsForReconciliation() {
        start(); var callback = provider.callback; runtime.setSuspended(true);
        callback.accept(IntegrationResult.ok(snapshot(100,999))); assertEquals(Status.STALE,read().status());
        provider.blockedFetch = new CompletableFuture<>(); runtime.setSuspended(false);
        assertEquals(Status.STALE,read().status()); provider.blockedFetch.complete(IntegrationResult.ok(snapshot(2,20)));
        assertEquals(Long.valueOf(20),read().data().count()); assertEquals(Status.READY,read().status());
    }
    @Test(timeout=3000) public void blockedRefreshDoesNotBlockOtherAccountOrDisconnect() throws Exception {
        start(); provider.blockedRefresh = new CompletableFuture<>(); var refresh = runtime.refresh(a);
        allow("b",true); runtime.restore(account("b"));
        assertTrue(store.read(binding("b"),Audience.MCP).isOk());
        runtime.disconnect(a).toCompletableFuture().get(1,TimeUnit.SECONDS);
        provider.blockedRefresh.complete(IntegrationResult.ok(account("a")));
        assertEquals(IntegrationError.NOT_AUTHORIZED,store.read(binding("a"),Audience.MCP).error());
        assertNull(runtime.account(a)); assertFalse(refresh.toCompletableFuture().join().isOk());
    }
    @Test public void refreshIsSingleFlightAcrossSuspendResume() {
        start(); provider.blockedRefresh = new CompletableFuture<>(); runtime.refresh(a); runtime.refresh(a);
        runtime.setSuspended(true); runtime.setSuspended(false); runtime.refresh(a);
        assertEquals(1,provider.refreshes); provider.blockedRefresh.complete(IntegrationResult.ok(account("a")));
        assertEquals(1,provider.refreshes);
    }
    @Test public void cancelAuthorizationRejectsLateSuccess() {
        provider.blockedAuth = new CompletableFuture<>(); var result = runtime.connect(request()); runtime.cancel("try");
        assertEquals(IntegrationError.CANCELLED,result.toCompletableFuture().join().error());
        provider.blockedAuth.complete(IntegrationResult.ok(account("a"))); assertNull(runtime.account(a));
    }
    @Test public void targetChangeRejectsLateAuthorization() {
        provider.blockedAuth = new CompletableFuture<>(); var result = runtime.connect(request()); runtime.setTarget("other",2);
        provider.blockedAuth.complete(IntegrationResult.ok(account("a")));
        assertEquals(IntegrationError.WRONG_TARGET,result.toCompletableFuture().join().error()); assertNull(runtime.account(a));
    }
    @Test public void wrongTargetAndExpiredAttemptsNeverReachProvider() {
        assertEquals(IntegrationError.WRONG_TARGET,runtime.connect(new ProviderAdapter.ConnectRequest("x","fake",Set.of(FOLLOWER_COUNT),"other",1,clock.wall+1)).toCompletableFuture().join().error());
        assertEquals(IntegrationError.EXPIRED,runtime.connect(new ProviderAdapter.ConnectRequest("x","fake",Set.of(FOLLOWER_COUNT),"tv",1,clock.wall)).toCompletableFuture().join().error());
    }
    @Test public void authorizedProviderDoesNotGrantMcpOrLocalAccess() {
        assertTrue(runtime.connect(request()).toCompletableFuture().join().isOk()); runtime.setActive(true);
        assertEquals(IntegrationError.NOT_AUTHORIZED,store.read(binding("a"),Audience.MCP).error());
        assertEquals(IntegrationError.NOT_AUTHORIZED,store.read(binding("a"),Audience.LOCAL_WIDGET).error());
    }
    @Test public void grantsAreReadAtDisclosureTimeAndAccountsRemainSeparate() {
        start(); allow("a",false); assertEquals(IntegrationError.NOT_AUTHORIZED,store.read(binding("a"),Audience.MCP).error());
        assertTrue(store.read(binding("a"),Audience.LOCAL_WIDGET).isOk());
        allow("b",true); runtime.restore(account("b")); assertEquals("b",store.read(binding("b"),Audience.MCP).value().accountId());
    }
    @Test public void providerRevocationErasesCachedAccessAndStopsSession() {
        start(); provider.validateError = IntegrationError.NOT_AUTHORIZED; runtime.reconcile(a);
        assertEquals(Status.RECONNECT_REQUIRED,runtime.account(a).health());
        assertEquals(IntegrationError.NOT_AUTHORIZED,store.read(binding("a"),Audience.MCP).error()); assertEquals(1,provider.closes);
    }
    @Test public void scopeReductionRemovesCachedDisclosure() {
        start(); provider.callback.accept(IntegrationResult.fail(IntegrationError.NOT_AUTHORIZED));
        assertEquals(IntegrationError.NOT_AUTHORIZED,store.read(binding("a"),Audience.MCP).error());
    }
    @Test public void offlineAndClockRollbackCannotReportLive() {
        start(); runtime.setOnline(false); assertEquals(Status.STALE,read().status());
        provider.blockedFetch = new CompletableFuture<>(); runtime.setOnline(true); assertEquals(Status.STALE,read().status());
        provider.blockedFetch.complete(IntegrationResult.ok(snapshot(2,2))); assertEquals(Status.READY,read().status());
        clock.wall -= 500; assertEquals(Status.STALE,read().status());
    }
    @Test public void monotonicExpirySurvivesWallClockChanges() {
        start(); clock.mono += 60_001; assertEquals(Status.STALE,read().status());
    }
    @Test public void timerReconcilesAndStopsWhenLastOwnerLeaves() {
        start(); int before = provider.validates; clock.advance(60_000); timer.fire();
        assertTrue(provider.validates > before); runtime.setActive(false); assertNull(timer.next);
    }
    @Test public void outOfOrderWrongAccountAndMalformedSnapshotsAreRejected() {
        start(); provider.callback.accept(IntegrationResult.ok(snapshot(5,5))); provider.callback.accept(IntegrationResult.ok(snapshot(4,4)));
        assertEquals(Long.valueOf(5),read().data().count());
        provider.callback.accept(IntegrationResult.ok(new SourceSnapshot(1,"fake","b",FOLLOWER_COUNT,6,clock.wall,clock.wall,clock.wall+1,Status.READY,SourceData.count(900L))));
        assertEquals(Long.valueOf(5),read().data().count());
        provider.callback.accept(IntegrationResult.ok(snapshot(6,-1))); assertEquals(Status.UNAVAILABLE,read().status());
    }
    @Test public void failedRefreshRequiresReconnectWithoutLeakingProviderException() {
        start(); provider.blockedRefresh = new CompletableFuture<>(); var result = runtime.refresh(a);
        provider.blockedRefresh.completeExceptionally(new IllegalStateException("secret-provider-body"));
        assertEquals(IntegrationError.RECONNECT_REQUIRED,result.toCompletableFuture().join().error());
        assertEquals(Status.RECONNECT_REQUIRED,runtime.account(a).health());
    }
    @Test public void disconnectedAccountCannotBeResurrectedByPendingAuthorization() {
        start(); provider.blockedAuth = new CompletableFuture<>(); var pending = runtime.connect(request());
        runtime.disconnect(a); provider.blockedAuth.complete(IntegrationResult.ok(account("a")));
        assertEquals(IntegrationError.CANCELLED,pending.toCompletableFuture().join().error());
        assertNull(runtime.account(a));
    }
    @Test public void refreshFailureClosesTheExistingSubscription() {
        start(); provider.blockedRefresh = new CompletableFuture<>(); runtime.refresh(a);
        provider.blockedRefresh.complete(IntegrationResult.fail(IntegrationError.NOT_AUTHORIZED));
        assertEquals(1,provider.closes);
    }
    @Test public void lateSubscriptionIsClosedAfterSuspension() {
        provider.blockedSubscription = new CompletableFuture<>(); start(); runtime.setSuspended(true);
        provider.blockedSubscription.complete(IntegrationResult.ok(() -> provider.closes++));
        assertEquals(1,provider.closes); assertEquals(Status.STALE,read().status());
    }
    @Test public void callbackCannotReportLiveBeforeReconciliationAfterRollback() {
        start(); clock.wall -= 500; assertEquals(Status.STALE,read().status());
        clock.wall += 1_000;
        provider.callback.accept(IntegrationResult.ok(snapshot(5,100)));
        assertEquals(Status.STALE,read().status());
    }
    @Test public void expiredAttemptUsesMonotonicTimeDespiteClockRollback() {
        provider.blockedAuth = new CompletableFuture<>(); var pending = runtime.connect(request());
        clock.mono += 60_001; clock.wall -= 500;
        provider.blockedAuth.complete(IntegrationResult.ok(account("a")));
        assertEquals(IntegrationError.EXPIRED,pending.toCompletableFuture().join().error());
    }
    Consumer<IntegrationResult<SourceSnapshot>> startTwoSourceSubscription() {
        allow("a",true);
        provider.validationAccount=new AccountConnection("fake","a","Demo",Set.of(FOLLOWER_COUNT,CREATOR_GOALS),Status.READY,clock.wall,clock.wall);
        runtime.restore(provider.validationAccount); runtime.setActive(true);
        return provider.callback;
    }
    void replaceWithCountSubscription() {
        provider.validationAccount=account("a"); runtime.reconcile(a);
        assertEquals(2,provider.subscribes); assertEquals(1,provider.closes);
    }
    @Test public void replacedSubscriptionSuccessCannotOverwriteCurrentSnapshot() {
        var old=startTwoSourceSubscription(); replaceWithCountSubscription();
        old.accept(IntegrationResult.ok(snapshot(100,999)));
        assertEquals(Long.valueOf(0),read().data().count());
        provider.callback.accept(IntegrationResult.ok(snapshot(101,42)));
        assertEquals(Long.valueOf(42),read().data().count()); assertEquals(Status.READY,read().status());
    }
    @Test public void replacedSubscriptionErrorCannotRevokeCurrentAccount() {
        var old=startTwoSourceSubscription(); replaceWithCountSubscription();
        old.accept(IntegrationResult.fail(IntegrationError.NOT_AUTHORIZED));
        assertEquals(Status.READY,runtime.account(a).health()); assertTrue(store.read(binding("a"),Audience.MCP).isOk());
        provider.callback.accept(IntegrationResult.fail(IntegrationError.NOT_AUTHORIZED));
        assertEquals(Status.RECONNECT_REQUIRED,runtime.account(a).health());
        assertEquals(IntegrationError.NOT_AUTHORIZED,store.read(binding("a"),Audience.MCP).error());
    }
    @Test public void replacingSubscriptionInvalidatesCallbacksBeforeClosingOldHandle() {
        var old=startTwoSourceSubscription();
        provider.onClose=() -> old.accept(IntegrationResult.fail(IntegrationError.NOT_AUTHORIZED));
        replaceWithCountSubscription();
        assertEquals(Status.READY,runtime.account(a).health());
        provider.callback.accept(IntegrationResult.ok(snapshot(100,42)));
        assertEquals(Long.valueOf(42),read().data().count());
    }
    @Test public void routineReconciliationKeepsOneSubscription() {
        start(); runtime.reconcile(a); assertEquals(1,provider.subscribes); assertEquals(0,provider.closes);
    }
    @Test public void failedFetchKeepsCachedDataUnavailable() {
        start(); provider.blockedFetch = new CompletableFuture<>(); runtime.reconcile(a);
        provider.blockedFetch.complete(IntegrationResult.fail(IntegrationError.UNAVAILABLE));
        assertEquals(Status.UNAVAILABLE,read().status());
    }
    @Test public void clockRollbackWithinFreshWindowInvalidatesUntilReconciled() {
        start(); clock.advance(10_000); assertEquals(Status.READY,read().status());
        clock.wall -= 5_000; assertEquals(Status.STALE,read().status());
        clock.wall += 10_000; assertEquals(Status.STALE,read().status());
        runtime.reconcile(a); assertEquals(Status.READY,read().status());
    }
    @Test public void unsampledClockRollbackStaysStaleUntilReconciliation() {
        start(); clock.advance(10_000); clock.wall -= 5_000;
        assertEquals(Status.STALE,read().status());
        clock.advance(1_000); assertEquals(Status.STALE,read().status());
        runtime.reconcile(a); assertEquals(Status.READY,read().status());
    }
    @Test public void smallClockSamplingDriftKeepsFreshDataReady() {
        start(); clock.advance(10_000); clock.mono += 10;
        assertEquals(Status.READY,read().status());
        clock.advance(10_000); clock.wall += 10;
        assertEquals(Status.READY,read().status());
    }
    @Test public void unsampledForwardClockStepStaysStaleUntilReconciliation() {
        start(); clock.advance(10_000); clock.wall += 5_000;
        assertEquals(Status.STALE,read().status());
        runtime.reconcile(a); assertEquals(Status.READY,read().status());
    }
    @Test public void accountHealthDoesNotRemainReadyAfterSnapshotExpiry() {
        start(); clock.advance(60_001); assertEquals(Status.STALE,runtime.account(a).health());
    }
    @Test public void fakeProviderPreservesSelectedCapabilitiesThroughValidation() {
        var fake = new FakeProvider(clock,Runnable::run,"demo");
        var request = new ProviderAdapter.ConnectRequest("goal","fake",Set.of(CREATOR_GOALS),"tv",1,clock.wall+60_000);
        var connected = fake.authorize(request).toCompletableFuture().join().value();
        var validated = fake.validate(new ProviderAdapter.AccountId("fake","demo")).toCompletableFuture().join().value();
        assertEquals(connected.grantedCapabilities(),validated.grantedCapabilities());
    }
    @Test public void subscriptionRevocationImmediatelyDeniesCachedData() {
        provider.blockedSubscription = new CompletableFuture<>(); start();
        provider.blockedSubscription.complete(IntegrationResult.fail(IntegrationError.NOT_AUTHORIZED));
        assertEquals(IntegrationError.NOT_AUTHORIZED,store.read(binding("a"),Audience.MCP).error());
        assertEquals(Status.RECONNECT_REQUIRED,runtime.account(a).health());
    }
    @Test public void invalidFetchCannotLeaveReadyCachedData() {
        start(); provider.blockedFetch = new CompletableFuture<>(); runtime.reconcile(a);
        provider.blockedFetch.complete(IntegrationResult.ok(snapshot(9,-1)));
        assertEquals(Status.UNAVAILABLE,read().status());
    }
    @Test public void restoredReconnectStateRequiresExplicitNewAuthorization() {
        allow("a",true);
        runtime.restore(new AccountConnection("fake","a","Demo",Set.of(FOLLOWER_COUNT),Status.RECONNECT_REQUIRED,clock.wall,clock.wall));
        runtime.setActive(true);
        assertEquals(Status.RECONNECT_REQUIRED,runtime.account(a).health());
        assertEquals(0,provider.validates);
        assertEquals(IntegrationError.NOT_AUTHORIZED,store.read(binding("a"),Audience.MCP).error());
    }
    @Test public void boundedAccountStoreRejectsOverflow() {
        for (int i=0; i<SnapshotStore.MAX_ACCOUNTS; i++) assertTrue(runtime.restore(account("id"+i)).isOk());
        assertEquals(IntegrationError.UNAVAILABLE,runtime.restore(account("overflow")).error());
    }
}
