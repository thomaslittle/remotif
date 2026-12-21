package com.gathin.tvhome.integrations;

import com.gathin.tvhome.core.integrations.*;
import java.util.*;
import java.util.concurrent.*;
import org.junit.Test;
import static org.junit.Assert.*;
import static com.gathin.tvhome.integrations.ProviderAdapter.*;

public class TwitchDeviceFlowTest {
    static final AccountId ACCOUNT = new AccountId("twitch", "42");
    static final class Clock implements IntegrationRuntime.Clock, IntegrationRuntime.Scheduler {
        long now=1_000_000, mono=100;
        final List<Job> jobs=new ArrayList<>();
        record Job(long at, Runnable task, boolean[] cancelled) {}
        public long wallMillis(){return now;}
        public long monotonicMillis(){return mono;}
        public IntegrationRuntime.Cancellable schedule(long delay,Runnable task){
            boolean[] c={false}; jobs.add(new Job(mono+delay,task,c)); return () -> c[0]=true;
        }
        void advance(long delta){
            long until=mono+delta;
            while(true){
                Job next=jobs.stream().filter(j->!j.cancelled[0]&&j.at<=until).min(Comparator.comparingLong(Job::at)).orElse(null);
                if(next==null)break;
                jobs.remove(next); now+=next.at-mono; mono=next.at; next.task.run();
            }
            now+=until-mono; mono=until;
        }
    }
    static final class Memory implements CredentialStore.Backend {
        byte[] bytes; boolean invalid, failWrite; Runnable afterWrite;
        public byte[] read() throws Exception { if(invalid)throw new Exception("synthetic key invalidation");return bytes==null?null:bytes.clone(); }
        public void write(byte[] b) throws Exception { if(invalid||failWrite)throw new Exception("synthetic write failure");bytes=b.clone(); if(afterWrite!=null){var callback=afterWrite;afterWrite=null;callback.run();} }
        public void erase() { bytes=null; }
    }
    static final class Http implements TwitchDeviceFlow.Http {
        final Deque<CompletableFuture<TwitchDeviceFlow.Reply>> replies=new ArrayDeque<>();
        final List<TwitchDeviceFlow.Request> calls=new ArrayList<>();
        public CompletionStage<TwitchDeviceFlow.Reply> send(TwitchDeviceFlow.Request r){
            calls.add(r); if(replies.isEmpty())throw new AssertionError("unexpected synthetic request: "+r);
            return replies.removeFirst();
        }
        void reply(int code,String body){replies.add(CompletableFuture.completedFuture(new TwitchDeviceFlow.Reply(code,body)));}
        CompletableFuture<TwitchDeviceFlow.Reply> pending(){var p=new CompletableFuture<TwitchDeviceFlow.Reply>();replies.add(p);return p;}
        void timeout(){var p=pending();p.completeExceptionally(new java.net.SocketTimeoutException("synthetic"));}
    }
    static final class Fixture {
        final Clock clock=new Clock(); final Http http=new Http(); final Memory memory=new Memory();
        final CredentialStore store=new CredentialStore(memory);
        final List<TwitchDeviceFlow.ConnectProgress> progress=new ArrayList<>();
        final TwitchAdapter adapter;
        Fixture(){this("public-test-client");}
        Fixture(String client){adapter=new TwitchAdapter(client,store,http,clock,clock,Runnable::run,"tv-test",7,progress::add);}
        ConnectRequest request(){return new ConnectRequest("attempt-test","twitch",Set.of(SourceId.FOLLOWER_COUNT),"tv-test",7,clock.now+600_000);}
        CompletionStage<IntegrationResult<AccountConnection>> begin(){return adapter.authorize(request());}
        void device(){http.reply(200,"{\"device_code\":\"private-device-SYNTHETIC\",\"user_code\":\"ABCD-EFGH\",\"verification_uri\":\"https://www.twitch.tv/activate?public=true&device-code=ABCD-EFGH\",\"expires_in\":120,\"interval\":2}");}
        void token(){http.reply(200,tokenJson("access-SYNTHETIC","refresh-SYNTHETIC"));}
        void validation(){http.reply(200,validationJson("public-test-client","42","[]",3600));}
        void connected(){device();token();validation();var result=begin();clock.advance(2000);assertTrue(result.toCompletableFuture().join().isOk());}
    }
    static String tokenJson(String a,String r){return "{\"access_token\":\""+a+"\",\"refresh_token\":\""+r+"\",\"token_type\":\"bearer\",\"scope\":[],\"expires_in\":3600}";}
    static String validationJson(String client,String user,String scopes,int expiry){return "{\"client_id\":\""+client+"\",\"user_id\":\""+user+"\",\"login\":\"test_broadcaster\",\"scopes\":"+scopes+",\"expires_in\":"+expiry+"}";}
    static <T> T ok(CompletionStage<IntegrationResult<T>> r){var v=r.toCompletableFuture().join();assertTrue(String.valueOf(v.error()),v.isOk());return v.value();}
    static void error(IntegrationError e,CompletionStage<? extends IntegrationResult<?>> r){assertEquals(e,r.toCompletableFuture().join().error());}

    @Test public void absentConfigurationAndWrongTargetNeverSend(){
        Fixture f=new Fixture("");error(IntegrationError.SETUP_REQUIRED,f.begin());assertTrue(f.http.calls.isEmpty());
        f=new Fixture();error(IntegrationError.WRONG_TARGET,f.adapter.authorize(new ConnectRequest("x","twitch",Set.of(SourceId.FOLLOWER_COUNT),"another-tv",7,f.clock.now+5000)));assertTrue(f.http.calls.isEmpty());
    }
    @Test public void pendingHonorsIntervalAndOnlySanitizedProgressLeavesTV(){
        Fixture f=new Fixture();f.device();f.http.reply(400,"{\"message\":\"authorization_pending\"}");f.token();f.validation();
        var result=f.begin();assertFalse(result.toCompletableFuture().isDone());f.clock.advance(1999);assertEquals(1,f.http.calls.size());
        f.clock.advance(1);assertEquals(2,f.http.calls.size());f.clock.advance(2000);assertTrue(ok(result).grantedCapabilities().equals(Set.of(SourceId.FOLLOWER_COUNT)));
        assertEquals("",f.http.calls.get(0).parameters.get("scopes"));
        assertFalse(f.progress.toString().contains("private-device"));assertFalse(f.progress.toString().contains("access-SYNTHETIC"));
        assertEquals("ABCD-EFGH",f.progress.get(0).userCode());
        assertEquals("{}",new com.google.gson.Gson().toJson(f.store.read(ACCOUNT).value()));
    }
    @Test public void slowDownAddsFiveAndTimeoutDoublesPollingDelay(){
        Fixture f=new Fixture();f.device();f.http.reply(400,"{\"error\":\"slow_down\"}");f.http.timeout();f.token();f.validation();
        var result=f.begin();f.clock.advance(2000);f.clock.advance(6999);assertEquals(2,f.http.calls.size());
        f.clock.advance(1);assertEquals(3,f.http.calls.size());f.clock.advance(13999);assertEquals(3,f.http.calls.size());
        f.clock.advance(1);ok(result);
    }
    @Test public void denialExpiryAndExplicitCancellationAreTerminal(){
        Fixture f=new Fixture();f.device();f.http.reply(400,"{\"error\":\"access_denied\"}");var r=f.begin();f.clock.advance(2000);error(IntegrationError.NOT_AUTHORIZED,r);
        f=new Fixture();f.device();var p=f.http.pending();r=f.begin();f.clock.advance(120_000);error(IntegrationError.EXPIRED,r);p.complete(new TwitchDeviceFlow.Reply(200,tokenJson("late","late-r")));assertFalse(f.store.read(ACCOUNT).isOk());
        f=new Fixture();f.device();p=f.http.pending();r=f.begin();f.clock.advance(2000);ok(f.adapter.cancel("attempt-test"));p.complete(new TwitchDeviceFlow.Reply(200,tokenJson("late","late-r")));error(IntegrationError.CANCELLED,r);assertFalse(f.store.read(ACCOUNT).isOk());
    }
    @Test public void cancelDuringValidationCannotInstallTokens(){
        Fixture f=new Fixture();f.device();f.token();var p=f.http.pending();var r=f.begin();f.clock.advance(2000);
        ok(f.adapter.cancel("attempt-test"));p.complete(new TwitchDeviceFlow.Reply(200,validationJson("public-test-client","42","[]",3600)));
        error(IntegrationError.CANCELLED,r);assertFalse(f.store.read(ACCOUNT).isOk());
    }
    @Test public void targetChangeAndClockRollbackDiscardLateAuthorization(){
        Fixture f=new Fixture();f.device();var p=f.http.pending();var r=f.begin();f.clock.advance(2000);f.adapter.setTarget("another-tv",8);p.complete(new TwitchDeviceFlow.Reply(200,tokenJson("late","late-r")));error(IntegrationError.CANCELLED,r);
        f=new Fixture();f.device();r=f.begin();f.clock.now-=3000;f.clock.advance(2000);error(IntegrationError.EXPIRED,r);assertEquals(1,f.http.calls.size());
    }
    @Test public void rejectUnsafeVerificationUriAndMalformedDeviceResponse(){
        for(String uri:List.of("http://www.twitch.tv/activate","https://www.twitch.tv.evil/activate","https://www.twitch.tv/activate?access_token=secret","https://user@www.twitch.tv/activate","https://www.twitch.tv/activate#secret")){
            Fixture f=new Fixture();f.http.reply(200,"{\"device_code\":\"private\",\"user_code\":\"ABCDEFGH\",\"expires_in\":120,\"interval\":2,\"verification_uri\":\""+uri+"\"}");error(IntegrationError.INVALID_DATA,f.begin());assertTrue(f.progress.isEmpty());
        }
    }
    @Test public void clientAndScopeMismatchCannotPersist(){
        for(String validation:List.of(validationJson("wrong-client","42","[]",3600),validationJson("public-test-client","","[]",3600),validationJson("public-test-client","42","[\"moderator:read:followers\"]",3600))){
            Fixture f=new Fixture();f.device();f.token();f.http.reply(200,validation);var r=f.begin();f.clock.advance(2000);error(IntegrationError.RECONNECT_REQUIRED,r);assertFalse(f.store.read(ACCOUNT).isOk());
        }
    }
    @Test public void countOnlyIgnoresFollowerIdentitiesAndRejectsMissingTotal(){
        Fixture f=new Fixture();f.connected();f.http.reply(200,"{\"total\":0,\"data\":[{\"user_name\":\"PRIVATE\"}]}");
        var binding=new SourceBinding(1,"twitch","42",SourceId.FOLLOWER_COUNT,Set.of("count"));var snap=ok(f.adapter.fetchSnapshot(binding));assertEquals(Long.valueOf(0),snap.data().count());assertNull(snap.data().followers());
        assertEquals(Map.of("broadcaster_id","42","first","1"),f.http.calls.get(f.http.calls.size()-1).parameters);
        f.http.reply(200,"{\"data\":[]}");error(IntegrationError.INVALID_DATA,f.adapter.fetchSnapshot(binding));
        f.http.reply(200,"{\"total\":1.5}");error(IntegrationError.INVALID_DATA,f.adapter.fetchSnapshot(binding));
    }
    @Test public void unsampledClockStepAndExpiredErrorNeverInstallCredentials(){
        Fixture f=new Fixture();f.device();var r=f.begin();f.clock.now+=5000;f.clock.advance(2000);error(IntegrationError.EXPIRED,r);assertEquals(1,f.http.calls.size());
        f=new Fixture();f.device();f.http.reply(400,"{\"message\":\"expired_token\"}");r=f.begin();f.clock.advance(2000);error(IntegrationError.EXPIRED,r);
    }
    @Test public void intervalDefaultAndRevokedCountDoNotLeakCachedAuthority(){
        Fixture f=new Fixture();f.http.reply(200,"{\"device_code\":\"private\",\"user_code\":\"ABCDEFGH\",\"expires_in\":120,\"verification_uri\":\"https://www.twitch.tv/activate\"}");
        f.token();f.validation();var r=f.begin();f.clock.advance(4999);assertEquals(1,f.http.calls.size());f.clock.advance(1);ok(r);
        f.http.reply(401,"{\"message\":\"synthetic unauthorized\"}");error(IntegrationError.RECONNECT_REQUIRED,f.adapter.fetchSnapshot(new SourceBinding(1,"twitch","42",SourceId.FOLLOWER_COUNT,Set.of("count"))));
        assertFalse(f.store.read(ACCOUNT).isOk());
    }
    @Test public void expiryDuringDurableCommitCannotLeaveUsableCredentials(){
        Fixture f=new Fixture();f.device();f.token();f.validation();f.memory.afterWrite=()->f.clock.advance(120_000);
        var result=f.begin();f.clock.advance(2000);error(IntegrationError.EXPIRED,result);assertFalse(f.store.read(ACCOUNT).isOk());
    }
}
