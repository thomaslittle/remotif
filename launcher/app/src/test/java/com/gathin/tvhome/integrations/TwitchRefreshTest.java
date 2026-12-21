package com.gathin.tvhome.integrations;

import com.gathin.tvhome.core.integrations.*;
import java.util.*;
import java.util.concurrent.*;
import org.junit.Test;
import static org.junit.Assert.*;
import static com.gathin.tvhome.integrations.TwitchDeviceFlowTest.*;

public class TwitchRefreshTest {
    @Test public void refreshIsSingleFlightAndAtomicallyReplacesPair(){
        Fixture f=new Fixture();f.connected();var p=f.http.pending();
        var a=f.adapter.refresh(ACCOUNT);var b=f.adapter.refresh(ACCOUNT);assertSame(a,b);assertEquals(4,f.http.calls.size());
        assertFalse(f.store.read(ACCOUNT).isOk()); // persisted claim blocks other readers and restart
        f.validation();p.complete(new TwitchDeviceFlow.Reply(200,tokenJson("new-a","new-r")));ok(a);
        var pair=f.store.read(ACCOUNT).value();assertEquals("new-a",pair.access);assertEquals("new-r",pair.refresh);
        assertFalse(f.http.calls.get(3).parameters.containsKey("client_secret"));
    }
    @Test public void crashAfterClaimAndAmbiguousResponseRequireReconnectWithoutRetry(){
        Fixture f=new Fixture();f.connected();f.http.timeout();error(IntegrationError.RECONNECT_REQUIRED,f.adapter.refresh(ACCOUNT));int calls=f.http.calls.size();
        error(IntegrationError.RECONNECT_REQUIRED,f.adapter.refresh(ACCOUNT));assertEquals(calls,f.http.calls.size());
        CredentialStore restored=new CredentialStore(f.memory);assertEquals(IntegrationError.RECONNECT_REQUIRED,restored.read(ACCOUNT).error());
        f=new Fixture();f.connected();f.http.pending();f.adapter.refresh(ACCOUNT);restored=new CredentialStore(f.memory);assertEquals(IntegrationError.RECONNECT_REQUIRED,restored.read(ACCOUNT).error());
    }
    @Test public void atomicWriteFailureNeverPublishesRotatedPair(){
        Fixture f=new Fixture();f.connected();var p=f.http.pending();var r=f.adapter.refresh(ACCOUNT);f.memory.failWrite=true;f.validation();p.complete(new TwitchDeviceFlow.Reply(200,tokenJson("new-a","new-r")));
        error(IntegrationError.RECONNECT_REQUIRED,r);f.memory.failWrite=false;assertEquals(IntegrationError.RECONNECT_REQUIRED,new CredentialStore(f.memory).read(ACCOUNT).error());
    }
    @Test public void invalidatedKeyRequiresReconnectWithoutNetwork(){
        Fixture f=new Fixture();f.connected();f.memory.invalid=true;CredentialStore restored=new CredentialStore(f.memory);assertEquals(IntegrationError.RECONNECT_REQUIRED,restored.read(ACCOUNT).error());
        assertEquals(IntegrationError.RECONNECT_REQUIRED,f.adapter.validate(ACCOUNT).toCompletableFuture().join().error());
    }
    @Test public void startupAndHourlyValidationAndAccountMismatch(){
        Fixture f=new Fixture();f.connected();int calls=f.http.calls.size();ok(f.adapter.validate(ACCOUNT));assertEquals(calls,f.http.calls.size());
        TwitchAdapter restarted=new TwitchAdapter("public-test-client",new CredentialStore(f.memory),f.http,f.clock,f.clock,Runnable::run,"tv-test",7,p->{});
        f.validation();ok(restarted.validate(ACCOUNT));assertEquals(calls+1,f.http.calls.size());
        f.clock.advance(3_600_000);f.http.reply(200,tokenJson("new-a","new-r"));f.validation();ok(restarted.validate(ACCOUNT));
        f.http.reply(200,tokenJson("newer-a","newer-r"));f.http.reply(200,validationJson("public-test-client","99","[]",3600));error(IntegrationError.RECONNECT_REQUIRED,restarted.refresh(ACCOUNT));
    }
    @Test public void disconnectErasesBeforeNetworkAndLateRefreshCannotRestore(){
        Fixture f=new Fixture();f.connected();var p=f.http.pending();var refresh=f.adapter.refresh(ACCOUNT);f.http.timeout();error(IntegrationError.UNAVAILABLE,f.adapter.disconnect(ACCOUNT));assertFalse(f.store.read(ACCOUNT).isOk());
        p.complete(new TwitchDeviceFlow.Reply(200,tokenJson("late-a","late-r")));error(IntegrationError.CANCELLED,refresh);assertFalse(new CredentialStore(f.memory).read(ACCOUNT).isOk());
    }
    @Test public void generationRejectsStaleReplacementAndSecretsAreRedacted(){
        Fixture f=new Fixture();f.connected();var pair=f.store.read(ACCOUNT).value();long gen=f.store.generation();f.store.clear();assertEquals(IntegrationError.CANCELLED,f.store.replace(ACCOUNT,pair,gen).error());
        assertFalse(pair.toString().contains("SYNTHETIC"));assertFalse(f.http.calls.toString().contains("SYNTHETIC"));
    }
    @Test public void hourlyValidationRunsBeforeUnexpiredTokensAndDetectsClockDiscontinuity(){
        Fixture f=new Fixture();f.device();f.http.reply(200,tokenJson("long-a","long-r").replace("3600","7200"));
        f.http.reply(200,validationJson("public-test-client","42","[]",7200));var r=f.begin();f.clock.advance(2000);ok(r);
        f.clock.advance(3_600_000);f.http.reply(200,validationJson("public-test-client","42","[]",3600));ok(f.adapter.validate(ACCOUNT));
        assertEquals(TwitchDeviceFlow.Endpoint.VALIDATE,f.http.calls.get(3).endpoint);
        f.clock.advance(10000);f.clock.now-=5000;f.validation();ok(f.adapter.validate(ACCOUNT));assertEquals(5,f.http.calls.size());
    }
    @Test public void targetChangeCompletesRefreshAndFencesLateResponse(){
        Fixture f=new Fixture();f.connected();var p=f.http.pending();var r=f.adapter.refresh(ACCOUNT);
        f.adapter.setTarget("other-tv",8);assertTrue(r.toCompletableFuture().isDone());error(IntegrationError.CANCELLED,r);
        p.complete(new TwitchDeviceFlow.Reply(200,tokenJson("late-a","late-r")));assertFalse(f.store.read(ACCOUNT).isOk());
    }
    @Test public void disconnectCannotEraseAnotherAccount(){
        Fixture f=new Fixture();f.connected();error(IntegrationError.NOT_AUTHORIZED,f.adapter.disconnect(new com.gathin.tvhome.integrations.ProviderAdapter.AccountId("twitch","99")));
        assertTrue(f.store.read(ACCOUNT).isOk());
    }
    @Test public void expiredInactiveRefreshIsNeverSent(){
        Fixture f=new Fixture();f.connected();f.clock.advance(30L*24*3_600_000);int n=f.http.calls.size();
        error(IntegrationError.RECONNECT_REQUIRED,f.adapter.refresh(ACCOUNT));assertEquals(n,f.http.calls.size());
    }
    @Test public void queuedDisconnectCannotEraseNewlyAuthorizedAccount(){
        Fixture f=new Fixture();f.connected();List<Runnable> tasks=new ArrayList<>();
        TwitchAdapter queued=new TwitchAdapter("public-test-client",f.store,f.http,f.clock,f.clock,tasks::add,"tv-test",7,p->{});
        var disconnected=queued.disconnect(ACCOUNT);var connected=queued.authorize(f.request());
        f.device();f.token();f.validation();tasks.remove(1).run();f.clock.advance(2000);ok(connected);
        tasks.remove(0).run();error(IntegrationError.CANCELLED,disconnected);assertTrue(f.store.read(ACCOUNT).isOk());
    }
    @Test public void concurrentRefreshForWrongAccountDoesNotShareAuthority(){
        Fixture f=new Fixture();f.connected();f.http.pending();f.adapter.refresh(ACCOUNT);
        var wrong=f.adapter.refresh(new com.gathin.tvhome.integrations.ProviderAdapter.AccountId("twitch","99"));
        assertTrue(wrong.toCompletableFuture().isDone());error(IntegrationError.NOT_AUTHORIZED,wrong);
    }
    @Test public void terminalProgressCannotCancelAnAlreadyCommittedConnection(){
        Fixture f=new Fixture();final TwitchAdapter[] holder=new TwitchAdapter[1];
        holder[0]=new TwitchAdapter("public-test-client",f.store,f.http,f.clock,f.clock,Runnable::run,"tv-test",7,
            progress->{if(progress.status()==TwitchDeviceFlow.ProgressStatus.READY)holder[0].cancel("attempt-test");});
        f.device();f.token();f.validation();var result=holder[0].authorize(f.request());f.clock.advance(2000);
        ok(result);assertTrue(f.store.read(ACCOUNT).isOk());
    }
    @Test public void startupRestoreDiscoversSanitizedAccountAndRequiresValidation(){
        Fixture f=new Fixture();f.connected();
        TwitchAdapter restarted=new TwitchAdapter("public-test-client",new CredentialStore(f.memory),f.http,f.clock,f.clock,Runnable::run,"tv-test",7,p->{});
        f.validation();var connection=ok(restarted.restore());assertEquals("42",connection.accountId());assertEquals(4,f.http.calls.size());
        String json=new com.google.gson.Gson().toJson(connection);assertFalse(json.contains("SYNTHETIC"));
    }
    @Test public void wrongAccountDisconnectLeavesCurrentRefreshUntouched(){
        Fixture f=new Fixture();f.connected();var pending=f.http.pending();var refresh=f.adapter.refresh(ACCOUNT);
        var wrong=new com.gathin.tvhome.integrations.ProviderAdapter.AccountId("twitch","99");
        error(IntegrationError.NOT_AUTHORIZED,f.adapter.disconnect(wrong));
        assertFalse("Wrong account must not cancel the real account's refresh",refresh.toCompletableFuture().isDone());
        assertSame(refresh,f.adapter.refresh(ACCOUNT));
        f.validation();pending.complete(new TwitchDeviceFlow.Reply(200,tokenJson("new-a","new-r")));ok(refresh);
        ok(f.adapter.validate(ACCOUNT));assertEquals("new-r",f.store.read(ACCOUNT).value().refresh);
    }
    @Test public void tokenStageStallTimesOutWithoutReusingClaimOrAcceptingLateToken(){
        Fixture f=new Fixture();f.connected();var pending=f.http.pending();var refresh=f.adapter.refresh(ACCOUNT);
        f.clock.advance(59_999);assertFalse(refresh.toCompletableFuture().isDone());assertSame(refresh,f.adapter.refresh(ACCOUNT));
        f.clock.advance(1);assertTrue("Refresh token stage needs an overall deadline",refresh.toCompletableFuture().isDone());
        error(IntegrationError.RECONNECT_REQUIRED,refresh);int calls=f.http.calls.size();
        error(IntegrationError.RECONNECT_REQUIRED,f.adapter.refresh(ACCOUNT));assertEquals(calls,f.http.calls.size());
        pending.complete(new TwitchDeviceFlow.Reply(200,tokenJson("late-a","late-r")));
        assertEquals(calls,f.http.calls.size());
        assertEquals(IntegrationError.RECONNECT_REQUIRED,new CredentialStore(f.memory).read(ACCOUNT).error());
    }
    @Test public void validationStageUsesOriginalRefreshDeadlineAndRejectsLateValidation(){
        Fixture f=new Fixture();f.connected();var token=f.http.pending();var refresh=f.adapter.refresh(ACCOUNT);
        f.clock.advance(45_000);var validation=f.http.pending();token.complete(new TwitchDeviceFlow.Reply(200,tokenJson("new-a","new-r")));
        f.clock.advance(14_999);assertFalse(refresh.toCompletableFuture().isDone());
        f.clock.advance(1);assertTrue("Token validation must share the original refresh deadline",refresh.toCompletableFuture().isDone());
        error(IntegrationError.RECONNECT_REQUIRED,refresh);
        validation.complete(new TwitchDeviceFlow.Reply(200,validationJson("public-test-client","42","[]",3600)));
        assertEquals(IntegrationError.RECONNECT_REQUIRED,new CredentialStore(f.memory).read(ACCOUNT).error());
    }
    @Test public void delayedSchedulerCannotAcceptTokenAfterLogicalDeadline(){
        Fixture f=new Fixture();f.connected();var token=f.http.pending();var refresh=f.adapter.refresh(ACCOUNT);
        f.clock.now+=60_000;f.clock.mono+=60_000; // deadline task hasn't been dispatched
        f.http.pending();token.complete(new TwitchDeviceFlow.Reply(200,tokenJson("late-a","late-r")));
        assertTrue("Callback must check elapsed time even if the timer is delayed",refresh.toCompletableFuture().isDone());
        error(IntegrationError.RECONNECT_REQUIRED,refresh);assertEquals(4,f.http.calls.size());
        assertEquals(IntegrationError.RECONNECT_REQUIRED,new CredentialStore(f.memory).read(ACCOUNT).error());
    }
    @Test public void successfulRefreshCancelsDeadlineAcrossBothStages(){
        Fixture f=new Fixture();f.connected();var token=f.http.pending();var refresh=f.adapter.refresh(ACCOUNT);
        f.clock.advance(30_000);var validation=f.http.pending();token.complete(new TwitchDeviceFlow.Reply(200,tokenJson("new-a","new-r")));
        f.clock.advance(29_999);validation.complete(new TwitchDeviceFlow.Reply(200,validationJson("public-test-client","42","[]",3600)));ok(refresh);
        f.clock.advance(24L*3_600_000);assertEquals("new-r",new CredentialStore(f.memory).read(ACCOUNT).value().refresh);
    }
    @Test public void repeatRefreshObservesDeadlineBeforeDelayedTimerDispatch(){
        Fixture f=new Fixture();f.connected();f.http.pending();var refresh=f.adapter.refresh(ACCOUNT);
        f.clock.now+=24L*3_600_000;f.clock.mono+=24L*3_600_000;
        var repeated=f.adapter.refresh(ACCOUNT);
        assertTrue("A repeated request must not return an expired unresolved flight",repeated.toCompletableFuture().isDone());
        error(IntegrationError.RECONNECT_REQUIRED,refresh);error(IntegrationError.RECONNECT_REQUIRED,repeated);
        assertEquals(4,f.http.calls.size());assertEquals(IntegrationError.RECONNECT_REQUIRED,new CredentialStore(f.memory).read(ACCOUNT).error());
    }
    @Test public void unknownAccountDisconnectCannotCancelPendingAuthorization(){
        Fixture f=new Fixture();f.device();var token=f.http.pending();var authorization=f.begin();f.clock.advance(2000);
        error(IntegrationError.NOT_AUTHORIZED,f.adapter.disconnect(new com.gathin.tvhome.integrations.ProviderAdapter.AccountId("twitch","99")));
        assertFalse(authorization.toCompletableFuture().isDone());
        f.validation();token.complete(new TwitchDeviceFlow.Reply(200,tokenJson("new-a","new-r")));ok(authorization);
    }
    @Test public void queuedDisconnectSurvivesRefreshDeadlineAndErasesMatchingAccount(){
        Fixture f=new Fixture();f.connected();List<Runnable> tasks=new ArrayList<>();
        TwitchAdapter adapter=new TwitchAdapter("public-test-client",f.store,f.http,f.clock,f.clock,tasks::add,"tv-test",7,p->{});
        var token=f.http.pending();var refresh=adapter.refresh(ACCOUNT);tasks.remove(0).run();
        var disconnected=adapter.disconnect(ACCOUNT);f.clock.advance(60_000);
        f.http.reply(200,"");tasks.remove(0).run();ok(disconnected);
        assertFalse(new CredentialStore(f.memory).read(ACCOUNT).isOk());
        int calls=f.http.calls.size();token.complete(new TwitchDeviceFlow.Reply(200,tokenJson("late-a","late-r")));
        assertEquals(calls,f.http.calls.size());assertFalse(f.store.read(ACCOUNT).isOk());
        assertTrue(refresh.toCompletableFuture().isDone());
    }
    @Test public void acceptedDisconnectFencesLateValidationBeforeQueuedErasure(){
        Fixture f=new Fixture();f.connected();List<Runnable> tasks=new ArrayList<>();
        TwitchAdapter adapter=new TwitchAdapter("public-test-client",f.store,f.http,f.clock,f.clock,tasks::add,"tv-test",7,p->{});
        var token=f.http.pending();var refresh=adapter.refresh(ACCOUNT);tasks.remove(0).run();
        var validation=f.http.pending();token.complete(new TwitchDeviceFlow.Reply(200,tokenJson("new-a","new-r")));
        var disconnected=adapter.disconnect(ACCOUNT);
        assertTrue("Accepted disconnect must fence refresh before queued disk work",refresh.toCompletableFuture().isDone());
        error(IntegrationError.CANCELLED,refresh);
        validation.complete(new TwitchDeviceFlow.Reply(200,validationJson("public-test-client","42","[]",3600)));
        assertEquals(IntegrationError.RECONNECT_REQUIRED,f.store.read(ACCOUNT).error());
        var read=adapter.validate(ACCOUNT);assertTrue(read.toCompletableFuture().isDone());error(IntegrationError.NOT_AUTHORIZED,read);
        f.http.reply(200,"");tasks.remove(0).run();ok(disconnected);assertFalse(f.store.read(ACCOUNT).isOk());
    }
    @Test public void wrongAccountDisconnectCannotFenceOrQueueWorkForKnownOwner(){
        Fixture f=new Fixture();f.connected();List<Runnable> tasks=new ArrayList<>();
        TwitchAdapter adapter=new TwitchAdapter("public-test-client",f.store,f.http,f.clock,f.clock,tasks::add,"tv-test",7,p->{});
        var token=f.http.pending();var refresh=adapter.refresh(ACCOUNT);tasks.remove(0).run();
        var wrong=adapter.disconnect(new com.gathin.tvhome.integrations.ProviderAdapter.AccountId("twitch","99"));
        assertTrue(wrong.toCompletableFuture().isDone());error(IntegrationError.NOT_AUTHORIZED,wrong);
        assertTrue(tasks.isEmpty());assertFalse(refresh.toCompletableFuture().isDone());
        f.validation();token.complete(new TwitchDeviceFlow.Reply(200,tokenJson("new-a","new-r")));ok(refresh);
    }
    @Test public void unverifiedQueuedDisconnectIsNotSupersededByRefreshTimeout(){
        Fixture f=new Fixture();f.connected();List<Runnable> tasks=new ArrayList<>();
        TwitchAdapter adapter=new TwitchAdapter("public-test-client",f.store,f.http,f.clock,f.clock,tasks::add,"tv-test",7,p->{});
        var refresh=adapter.refresh(ACCOUNT);var disconnected=adapter.disconnect(ACCOUNT);
        f.clock.advance(60_000);error(IntegrationError.RECONNECT_REQUIRED,refresh);
        f.http.reply(200,"");tasks.remove(1).run();ok(disconnected);
        tasks.remove(0).run();assertFalse(new CredentialStore(f.memory).read(ACCOUNT).isOk());
    }
}
