package com.gathin.tvhome.integrations;

import android.content.Context;
import com.gathin.tvhome.core.integrations.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.function.*;
import static com.gathin.tvhome.integrations.TwitchDeviceFlow.*;
import static com.gathin.tvhome.integrations.CredentialStore.*;

/** TV-owned Twitch count slice, intentionally unwired. This is a provider implementation,
 * NOT a native-consent boundary: the future TV/phone dispatcher must authenticate native
 * actions before calling authorize/cancel/disconnect. MCP must never receive this object.
 * Count-only requests no scopes and publishes no follower identities. Other capabilities
 * remain unavailable until their own adapters/consent paths exist.
 * One adapter + CredentialStore per TV process, shared by Home and screensaver runtime.
 */
public final class TwitchAdapter implements ProviderAdapter {
    private static final Set<SourceId> COUNT=Set.of(SourceId.FOLLOWER_COUNT);
    private static final long HOUR=3_600_000, REFRESH_INACTIVE=30L*24*HOUR, REFRESH_TIMEOUT=60_000;
    private final Object gate=new Object();
    private final String client;
    private final CredentialStore credentials;
    private final Http http;
    private final IntegrationRuntime.Clock clock;
    private final IntegrationRuntime.Scheduler scheduler;
    private final Executor executor;
    private final TwitchDeviceFlow flow;
    private String target;
    private long targetRevision,epoch,controlRevision,revision,lastValidated=-1,lastWall=-1;
    private transient String validatedAccess;
    private ConnectRequest connecting;
    private AccountId refreshAccount;
    // Populated only by credential-owner reads/commits, never by a caller-supplied account ID.
    private AccountId knownAccount,disconnecting;
    private long refreshStarted;
    private IntegrationRuntime.Cancellable refreshTimer;
    private CompletableFuture<IntegrationResult<AccountConnection>> connectResult,refreshFlight;
    TwitchAdapter(String client,CredentialStore store,Http http,IntegrationRuntime.Clock clock,
            IntegrationRuntime.Scheduler scheduler,Executor executor,String target,long targetRevision,
            Consumer<ConnectProgress> progress){
        this.client=client==null?"":client;this.credentials=Objects.requireNonNull(store);this.http=Objects.requireNonNull(http);
        this.clock=Objects.requireNonNull(clock);this.scheduler=Objects.requireNonNull(scheduler);this.executor=Objects.requireNonNull(executor);
        this.target=Objects.requireNonNull(target);this.targetRevision=targetRevision;
        flow=new TwitchDeviceFlow(gate,this.client,http,clock,scheduler,Objects.requireNonNull(progress));
    }
    /** Construction performs no OAuth/API calls. Supply only an owner-configured PUBLIC client
     * ID (never a secret), dedicated bounded I/O executor, monotonic clock and queued scheduler.
     * An absent client ID remains SETUP_REQUIRED. UI/manifest/registration are separate work.
     */
    public static TwitchAdapter android(Context context,String publicClientId,IntegrationRuntime.Clock clock,
            IntegrationRuntime.Scheduler scheduler,Executor io,String tvId,long targetRevision,Consumer<ConnectProgress> progress){
        return new TwitchAdapter(publicClientId,CredentialStore.android(context),https(io),clock,scheduler,io,tvId,targetRevision,progress);
    }
    /** Host must call together with IntegrationRuntime.setTarget; selection changes invalidate
     * all outstanding adapter results too. Existing TV credentials are retained; a refresh
     * already sent remains claimed/ambiguous until explicit reconnect.
     */
    public void setTarget(String tvId,long revision){
        CompletableFuture<IntegrationResult<AccountConnection>> pending;
        synchronized(gate){
            if(target.equals(tvId)&&targetRevision==revision)return;
            target=Objects.requireNonNull(tvId);targetRevision=revision;controlRevision++;disconnecting=null;epoch++;invalidateRefresh();validatedAccess=null;
            pending=connectResult;connecting=null;connectResult=null;
            flow.cancelAll();
        }
        if(pending!=null)pending.complete(IntegrationResult.fail(IntegrationError.CANCELLED));
    }
    private void clearRefresh(){
        if(refreshTimer!=null)refreshTimer.cancel();refreshTimer=null;
        refreshFlight=null;refreshAccount=null;
    }
    private void invalidateRefresh(){
        var previous=refreshFlight;clearRefresh();
        if(previous!=null)previous.complete(IntegrationResult.fail(IntegrationError.CANCELLED));
    }
    /** Same monotonic deadline covers queuing, token exchange and validation. The durable
     * claim remains non-reusable on timeout, and epoch fencing rejects every late reply.
     * Call under gate, including from callbacks in case the scheduler was suspended/delayed.
     */
    private void expireRefreshIfDue(long operation){
        if(epoch!=operation||refreshFlight==null)return;
        long elapsed=clock.monotonicMillis()-refreshStarted;
        if(elapsed>=0&&elapsed<REFRESH_TIMEOUT)return;
        var expired=refreshFlight;epoch++;validatedAccess=null;clearRefresh();
        expired.complete(IntegrationResult.fail(IntegrationError.RECONNECT_REQUIRED));
    }
    private void finishRefresh(CompletableFuture<IntegrationResult<AccountConnection>> result,IntegrationResult<AccountConnection> reply){
        if(refreshFlight==result)clearRefresh();
        result.complete(reply);
    }
    private boolean configured(){return client.matches("[A-Za-z0-9_-]{1,128}");}
    private static boolean accountId(AccountId id){return id!=null&&"twitch".equals(id.provider())&&id.accountId()!=null&&id.accountId().matches("[0-9]{1,128}");}
    private static <T> CompletionStage<IntegrationResult<T>> completed(IntegrationError error){return CompletableFuture.completedFuture(IntegrationResult.fail(error));}
    private <T> CompletionStage<IntegrationResult<T>> io(Supplier<CompletionStage<IntegrationResult<T>>> task){
        CompletableFuture<IntegrationResult<T>> result=new CompletableFuture<>();
        try{executor.execute(()->{
            try{task.get().whenComplete((value,error)->result.complete(error==null&&value!=null?value:IntegrationResult.fail(IntegrationError.UNAVAILABLE)));}
            catch(RuntimeException ignored){result.complete(IntegrationResult.fail(IntegrationError.UNAVAILABLE));}
        });}catch(RuntimeException ignored){result.complete(IntegrationResult.fail(IntegrationError.UNAVAILABLE));}
        return result;
    }
    public CompletionStage<IntegrationResult<AccountConnection>> authorize(ConnectRequest request){
        if(!configured())return completed(IntegrationError.SETUP_REQUIRED);
        if(request==null||!"twitch".equals(request.provider())||!COUNT.equals(request.capabilities())
            ||request.attemptId()==null||!request.attemptId().matches("[A-Za-z0-9_.:-]{1,128}"))return completed(IntegrationError.NOT_AUTHORIZED);
        final long operation;
        final CompletableFuture<IntegrationResult<AccountConnection>> result=new CompletableFuture<>();
        synchronized(gate){
            if(!target.equals(request.targetId())||targetRevision!=request.targetRevision())return completed(IntegrationError.WRONG_TARGET);
            if(request.expiresAt()<=clock.wallMillis()||request.expiresAt()-clock.wallMillis()>86_400_000)return completed(IntegrationError.EXPIRED);
            if(connecting!=null)return completed(IntegrationError.UNAVAILABLE);
            controlRevision++;disconnecting=null;knownAccount=null;
            connecting=request;connectResult=result;operation=++epoch;invalidateRefresh();validatedAccess=null;
        }
        io(()->{
            synchronized(gate){
                if(operation!=epoch||connecting!=request)return completed(IntegrationError.CANCELLED);
                var reset=credentials.clear();if(!reset.isOk())return completed(reset.error());
                long generation=credentials.generation();
                return flow.start(request,tokens->accept(tokens,null,operation,generation,request));
            }
        }).whenComplete((reply,error)->{
            synchronized(gate){
                if(connecting==request){connecting=null;connectResult=null;}
                result.complete(error==null?reply:IntegrationResult.fail(IntegrationError.UNAVAILABLE));
            }
        });
        return result;
    }
    public CompletionStage<IntegrationResult<Done>> cancel(String attemptId){
        CompletableFuture<IntegrationResult<AccountConnection>> pending;
        synchronized(gate){
            if(connecting==null||!connecting.attemptId().equals(attemptId))return CompletableFuture.completedFuture(IntegrationResult.ok(Done.DONE));
            controlRevision++;epoch++;invalidateRefresh();pending=connectResult;connecting=null;connectResult=null;flow.cancel(attemptId);
        }
        pending.complete(IntegrationResult.fail(IntegrationError.CANCELLED));
        return CompletableFuture.completedFuture(IntegrationResult.ok(Done.DONE));
    }
    /** Startup recovery without asking the host to persist an account ID beside credentials.
     * Returns sanitized identity only after validation. Host passes success to runtime.restore;
     * local/MCP grants remain separate, and missing/ambiguous credentials never create access.
     */
    public CompletionStage<IntegrationResult<AccountConnection>> restore(){
        if(!configured())return completed(IntegrationError.SETUP_REQUIRED);
        return io(()->{
            var stored=credentials.current();if(!stored.isOk())return completed(stored.error());
            return validate(new AccountId("twitch",stored.value().user));
        });
    }
    /** Validate at startup and at least hourly while active. Runtime calls this before each
     * reconciliation; a fresh adapter has no validation cache. Local expiry prompts refresh.
     * Revocation/client/account/scope failures end local authority; transient failures stay stale.
     */
    public CompletionStage<IntegrationResult<AccountConnection>> validate(AccountId id){
        if(!configured())return completed(IntegrationError.SETUP_REQUIRED);
        if(!accountId(id))return completed(IntegrationError.NOT_AUTHORIZED);
        synchronized(gate){if(disconnecting!=null)return completed(IntegrationError.NOT_AUTHORIZED);}
        return io(()->{
            TokenPair pair;long operation,generation;
            synchronized(gate){
                if(disconnecting!=null)return completed(IntegrationError.NOT_AUTHORIZED);
                var read=credentials.read(id);if(!read.isOk())return completed(read.error());pair=read.value();knownAccount=id;
                if(!client.equals(pair.client)||!pair.scopes.isEmpty())return reconnect();
                if(pair.expiresAt<=clock.wallMillis())return refresh(id);
                long elapsed=clock.monotonicMillis()-lastValidated;
                if(pair.access.equals(validatedAccess)&&lastValidated>=0&&elapsed>=0&&elapsed<HOUR&&clock.wallMillis()>=lastWall
                    &&Math.abs((clock.wallMillis()-lastWall)-elapsed)<=1000)
                    return CompletableFuture.completedFuture(IntegrationResult.ok(connection(pair)));
                operation=epoch;generation=credentials.generation();
            }
            return validatePair(pair,operation,generation);
        });
    }
    private CompletionStage<IntegrationResult<AccountConnection>> validatePair(TokenPair pair,long operation,long generation){
        return call(http,new Request(Endpoint.VALIDATE,Map.of(),Map.of("Authorization","OAuth "+pair.access)))
            .handle((reply,error)->{
                synchronized(gate){
                    if(operation!=epoch||generation!=credentials.generation())return IntegrationResult.<AccountConnection>fail(IntegrationError.CANCELLED);
                    if(error!=null||reply==null||reply.status>=500||reply.status==429)return IntegrationResult.<AccountConnection>fail(IntegrationError.UNAVAILABLE);
                    try{
                        if(reply.status!=200)throw new IllegalArgumentException();
                        identity(reply,pair.user,pair.scopes);
                        validatedAccess=pair.access;lastValidated=clock.monotonicMillis();lastWall=clock.wallMillis();
                        return IntegrationResult.ok(connection(pair));
                    }catch(RuntimeException invalid){credentials.clear();validatedAccess=null;return IntegrationResult.<AccountConnection>fail(IntegrationError.RECONNECT_REQUIRED);}
                }
            });
    }
    private CompletionStage<IntegrationResult<AccountConnection>> reconnect(){credentials.clear();validatedAccess=null;return completed(IntegrationError.RECONNECT_REQUIRED);}
    public CompletionStage<IntegrationResult<AccountConnection>> refresh(AccountId id){
        if(!configured())return completed(IntegrationError.SETUP_REQUIRED);
        if(!accountId(id))return completed(IntegrationError.NOT_AUTHORIZED);
        final long operation;
        final CompletableFuture<IntegrationResult<AccountConnection>> result;
        synchronized(gate){
            if(disconnecting!=null)return completed(IntegrationError.NOT_AUTHORIZED);
            if(refreshFlight!=null){
                if(!id.equals(refreshAccount))return completed(IntegrationError.NOT_AUTHORIZED);
                expireRefreshIfDue(epoch);
                if(refreshFlight!=null)return refreshFlight;
            }
            operation=epoch;result=new CompletableFuture<>();refreshFlight=result;refreshAccount=id;
            refreshStarted=clock.monotonicMillis();
            refreshTimer=scheduler.schedule(REFRESH_TIMEOUT,()->{synchronized(gate){expireRefreshIfDue(operation);}});
        }
        io(()->{
            Claim claim;
            synchronized(gate){
                expireRefreshIfDue(operation);
                if(operation!=epoch)return completed(IntegrationError.CANCELLED);
                var read=credentials.read(id);if(!read.isOk())return completed(read.error());
                TokenPair old=read.value();knownAccount=id;long inactive=clock.wallMillis()-old.refreshedAt;
                if(!client.equals(old.client)||!old.scopes.isEmpty()||inactive<0||inactive>=REFRESH_INACTIVE)return reconnect();
                var claimed=credentials.beginRefresh(id);if(!claimed.isOk())return completed(claimed.error());
                claim=claimed.value();validatedAccess=null;
                expireRefreshIfDue(operation);
                if(operation!=epoch)return completed(IntegrationError.CANCELLED);
            }
            return call(http,new Request(Endpoint.TOKEN,Map.of("client_id",client,"grant_type","refresh_token","refresh_token",claim.pair.refresh),Map.of()))
                .handle((reply,error)->{
                    synchronized(gate){expireRefreshIfDue(operation);if(operation!=epoch)return TwitchAdapter.<AccountConnection>completed(IntegrationError.CANCELLED);}
                    // A response could have been lost AFTER Twitch consumed the single-use token.
                    // Leave the durable claim in place on every ambiguous/protocol failure.
                    if(error!=null||reply==null||reply.status!=200)return TwitchAdapter.<AccountConnection>completed(IntegrationError.RECONNECT_REQUIRED);
                    try{return accept(tokens(reply),claim.pair,operation,claim.generation,null);}
                    catch(RuntimeException invalid){return TwitchAdapter.<AccountConnection>completed(IntegrationError.RECONNECT_REQUIRED);}
                }).thenCompose(Function.identity());
        }).whenComplete((reply,error)->{
            synchronized(gate){
                finishRefresh(result,error==null?reply:IntegrationResult.fail(IntegrationError.RECONNECT_REQUIRED));
            }
        });
        return result;
    }
    private CompletionStage<IntegrationResult<AccountConnection>> accept(Tokens tokens,TokenPair previous,long operation,long generation,ConnectRequest request){
        if(previous!=null)synchronized(gate){
            expireRefreshIfDue(operation);
            if(operation!=epoch)return completed(IntegrationError.CANCELLED);
        }
        return call(http,new Request(Endpoint.VALIDATE,Map.of(),Map.of("Authorization","OAuth "+tokens.access))).handle((reply,error)->{
            synchronized(gate){
                if(previous!=null)expireRefreshIfDue(operation);
                if(operation!=epoch||generation!=credentials.generation())return IntegrationResult.<AccountConnection>fail(IntegrationError.CANCELLED);
                if(request!=null&&!flow.current(request))return IntegrationResult.<AccountConnection>fail(IntegrationError.EXPIRED);
                if(error!=null||reply==null)return IntegrationResult.<AccountConnection>fail(previous==null?IntegrationError.UNAVAILABLE:IntegrationError.RECONNECT_REQUIRED);
                try{
                    if(reply.status!=200)throw new IllegalArgumentException();
                    var json=identity(reply,previous==null?null:previous.user,tokens.scopes);
                    long lifetime=Math.min(tokens.expiresIn,seconds(json,"expires_in",31_536_000));
                    long now=clock.wallMillis();
                    TokenPair pair=new TokenPair(tokens.access,tokens.refresh,client,text(json,"user_id",128),
                        IntegrationJson.sanitizeDisplay(text(json,"login",256)),tokens.scopes,Math.addExact(now,lifetime*1000),now,previous==null?now:previous.connectedAt);
                    AccountConnection connection=connection(pair);IntegrationJson.validate(connection);
                    if(previous!=null){expireRefreshIfDue(operation);if(operation!=epoch)return IntegrationResult.<AccountConnection>fail(IntegrationError.CANCELLED);}
                    var saved=credentials.replace(new AccountId("twitch",pair.user),pair,generation);
                    if(!saved.isOk())return IntegrationResult.<AccountConnection>fail(saved.error());
                    if(operation!=epoch || (request!=null&&!flow.current(request))){
                        credentials.clear();
                        return IntegrationResult.<AccountConnection>fail(operation!=epoch?IntegrationError.CANCELLED:IntegrationError.EXPIRED);
                    }
                    knownAccount=new AccountId("twitch",pair.user);
                    validatedAccess=pair.access;lastValidated=clock.monotonicMillis();lastWall=now;
                    var answer=IntegrationResult.ok(connection);
                    // Credential installation and terminal success share the cancellation guard.
                    // There must be no gap where Cancel can win after credentials were installed.
                    if(request!=null)flow.complete(request,answer);
                    // Rotation and terminal refresh success are one guarded commit; a timer
                    // cannot report reconnect after this pair has become usable.
                    else finishRefresh(refreshFlight,answer);
                    return answer;
                }catch(RuntimeException invalid){return IntegrationResult.<AccountConnection>fail(IntegrationError.RECONNECT_REQUIRED);}
            }
        });
    }
    private com.google.gson.JsonObject identity(Reply reply,String expectedUser,Set<String> expectedScopes){
        var json=json(reply);String user=text(json,"user_id",128);
        if(!client.equals(text(json,"client_id",128))||!user.matches("[0-9]{1,128}")||(expectedUser!=null&&!expectedUser.equals(user))
            ||!expectedScopes.equals(scopes(json,"scopes")))throw new IllegalArgumentException();
        seconds(json,"expires_in",31_536_000);text(json,"login",256);return json;
    }
    private AccountConnection connection(TokenPair pair){return new AccountConnection("twitch",pair.user,pair.login,COUNT,Status.READY,pair.connectedAt,clock.wallMillis());}
    public CompletionStage<IntegrationResult<SourceSnapshot>> fetchSnapshot(SourceBinding binding){
        try{IntegrationJson.validate(binding);}catch(RuntimeException invalid){return completed(IntegrationError.INVALID_DATA);}
        if(!"twitch".equals(binding.provider())||binding.sourceId()!=SourceId.FOLLOWER_COUNT)return completed(IntegrationError.NOT_AUTHORIZED);
        AccountId id=new AccountId(binding.provider(),binding.accountId());
        return validate(id).thenCompose(valid->{
            if(!valid.isOk())return completed(valid.error());
            return io(()->{
                TokenPair pair;long operation,generation;
                synchronized(gate){if(disconnecting!=null)return completed(IntegrationError.NOT_AUTHORIZED);var read=credentials.read(id);if(!read.isOk())return completed(read.error());pair=read.value();operation=epoch;generation=credentials.generation();}
                return call(http,new Request(Endpoint.FOLLOWERS,Map.of("broadcaster_id",pair.user,"first","1"),Map.of("Authorization","Bearer "+pair.access,"Client-Id",client)))
                    .handle((reply,error)->{
                        synchronized(gate){
                            if(operation!=epoch||generation!=credentials.generation())return IntegrationResult.<SourceSnapshot>fail(IntegrationError.CANCELLED);
                            if(error!=null||reply==null)return IntegrationResult.<SourceSnapshot>fail(IntegrationError.UNAVAILABLE);
                            if(reply.status==401||reply.status==403){credentials.clear();validatedAccess=null;return IntegrationResult.<SourceSnapshot>fail(IntegrationError.RECONNECT_REQUIRED);}
                            if(reply.status!=200)return IntegrationResult.<SourceSnapshot>fail(IntegrationError.UNAVAILABLE);
                            try{
                                long count=integer(json(reply),"total",9_007_199_254_740_991L),now=clock.wallMillis();
                                SourceSnapshot snapshot=new SourceSnapshot(1,"twitch",pair.user,SourceId.FOLLOWER_COUNT,++revision,now,now,now+60_000,Status.READY,SourceData.count(count));
                                IntegrationJson.validate(snapshot);return IntegrationResult.ok(snapshot);
                            }catch(RuntimeException invalid){return IntegrationResult.<SourceSnapshot>fail(IntegrationError.INVALID_DATA);}
                        }
                    });
            });
        });
    }
    public CompletionStage<IntegrationResult<Subscription>> subscribe(AccountId id,Set<SourceId> sources,Consumer<IntegrationResult<SourceSnapshot>> listener){
        if(!accountId(id)||sources==null||!COUNT.containsAll(sources))return completed(IntegrationError.NOT_AUTHORIZED);
        // Count is reconciled by IntegrationRuntime's 60-second timer; no EventSub in this slice.
        return CompletableFuture.completedFuture(IntegrationResult.ok(()->{}));
    }
    public CompletionStage<IntegrationResult<Done>> unsubscribe(AccountId id){return CompletableFuture.completedFuture(IntegrationResult.ok(Done.DONE));}
    /** Caller holds gate and has verified ownership. Fence immediately, before queued disk
     * work. Native control revisions are independent of background refresh-timeout epochs.
     */
    private long acceptDisconnect(AccountId id){
        long accepted=++controlRevision;epoch++;disconnecting=id;validatedAccess=null;
        var auth=connectResult;var attempt=connecting;connecting=null;connectResult=null;
        var refresh=refreshFlight;clearRefresh();
        if(attempt!=null)flow.cancel(attempt.attemptId());
        if(auth!=null)auth.complete(IntegrationResult.fail(IntegrationError.CANCELLED));
        if(refresh!=null)refresh.complete(IntegrationResult.fail(IntegrationError.CANCELLED));
        return accepted;
    }
    public CompletionStage<IntegrationResult<Done>> disconnect(AccountId id){
        if(!accountId(id))return completed(IntegrationError.NOT_AUTHORIZED);
        final long operation;
        final boolean accepted;
        synchronized(gate){
            if(knownAccount!=null&&!knownAccount.equals(id))return completed(IntegrationError.NOT_AUTHORIZED);
            if(disconnecting!=null)return completed(IntegrationError.UNAVAILABLE);
            accepted=knownAccount!=null;
            operation=accepted?acceptDisconnect(id):controlRevision;
        }
        return io(()->{
            TokenPair pair;IntegrationResult<Done> erased;
            synchronized(gate){
                if(operation!=controlRevision)return completed(IntegrationError.CANCELLED);
                pair=credentials.forRevocation(id);
                // An unverified account request has no authority to cancel native auth.
                if(!accepted&&pair==null&&credentials.current().error()==IntegrationError.NOT_AUTHORIZED)return completed(IntegrationError.NOT_AUTHORIZED);
                erased=credentials.clearAccount(id);
                if(erased.error()==IntegrationError.NOT_AUTHORIZED)return completed(erased.error());
                long acceptedRevision=accepted?operation:acceptDisconnect(id);
                if(acceptedRevision==controlRevision){
                    disconnecting=null;
                    if(erased.isOk())knownAccount=null;
                }
            }
            if(!erased.isOk())return completed(erased.error());
            if(pair==null)return CompletableFuture.completedFuture(IntegrationResult.ok(Done.DONE));
            if(!configured())return completed(IntegrationError.SETUP_REQUIRED);
            return call(http,new Request(Endpoint.REVOKE,Map.of("client_id",client,"token",pair.access),Map.of()))
                .handle((reply,error)->error==null&&reply!=null&&reply.status==200?IntegrationResult.ok(Done.DONE):IntegrationResult.fail(IntegrationError.UNAVAILABLE));
        });
    }
}
