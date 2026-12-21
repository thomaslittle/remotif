package com.gathin.tvhome.integrations;

import com.gathin.tvhome.core.integrations.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.function.Supplier;
import static com.gathin.tvhome.integrations.ProviderAdapter.*;

/** TV-internal lifecycle coordinator, deliberately unwired to Android or any public bridge.
 * Native TV/phone consent must be enforced by the future host before connect/restore; these
 * methods neither establish native authority nor grant local/MCP disclosure.
 * Hosts balance setActive(true/false) once per Home/dream transition. Suspension and network
 * state are independent of ownership. The injected scheduler must enqueue, never run inline.
 */
public final class IntegrationRuntime {
    public interface Clock { long wallMillis(); long monotonicMillis(); }
    public interface Cancellable { void cancel(); }
    public interface Scheduler { Cancellable schedule(long delayMillis, Runnable task); }
    private static final long RECONCILE_MS = 60_000;
    private final Object guard = new Object();
    private final ProviderAdapter adapter;
    private final SnapshotStore store;
    private final Clock clock;
    private final Scheduler scheduler;
    private final Map<AccountId, State> accounts = new HashMap<>();
    private int owners;
    private boolean suspended, online = true;
    private String target;
    private long targetRevision, sequence, timerGeneration, lastWall;
    private Cancellable timer;
    private Attempt attempt;
    private static final class State {
        AccountConnection connection;
        long generation, subscriptionGeneration;
        boolean busy, blocked;
        Subscription subscription;
        Set<SourceId> subscriptionSources=Set.of();
        CompletableFuture<IntegrationResult<AccountConnection>> refresh;
        State(AccountConnection c, long generation) { connection = c; this.generation = generation; }
    }
    private static final class Attempt {
        final ConnectRequest request;
        final long started, lifetime;
        final CompletableFuture<IntegrationResult<AccountConnection>> result = new CompletableFuture<>();
        Attempt(ConnectRequest request, Clock clock) {
            this.request=request; started=clock.monotonicMillis(); lifetime=request.expiresAt()-clock.wallMillis();
        }
        boolean expired(Clock clock) {
            long elapsed=clock.monotonicMillis()-started;
            return clock.wallMillis()>=request.expiresAt() || elapsed<0 || elapsed>=lifetime;
        }
    }
    public IntegrationRuntime(ProviderAdapter adapter, SnapshotStore store, Clock clock, Scheduler scheduler,
                              String targetId, long targetRevision) {
        this.adapter=Objects.requireNonNull(adapter); this.store=Objects.requireNonNull(store);
        this.clock=Objects.requireNonNull(clock); this.scheduler=Objects.requireNonNull(scheduler);
        this.target=Objects.requireNonNull(targetId); this.targetRevision=targetRevision;
        lastWall=clock.wallMillis();
    }
    private boolean running() { return owners > 0 && !suspended && online; }
    private boolean current(AccountId id, State s, long generation) {
        return accounts.get(id) == s && s.generation == generation && running() && !s.blocked;
    }
    private static AccountId id(AccountConnection c) { return new AccountId(c.provider(),c.accountId()); }
    private void health(State s, Status status) {
        var c=s.connection;
        s.connection=new AccountConnection(c.provider(),c.accountId(),c.displayIdentity(),c.grantedCapabilities(),status,
            c.connectedAt(),Math.max(c.updatedAt(),clock.wallMillis()));
    }
    /** Only for accounts restored by a trusted, credential-owning adapter. No grants are created. */
    public IntegrationResult<Done> restore(AccountConnection c) {
        try { IntegrationJson.validate(c); } catch (RuntimeException e) { return IntegrationResult.fail(IntegrationError.INVALID_DATA); }
        AccountId key=id(c);
        synchronized (guard) {
            if (accounts.containsKey(key)) return IntegrationResult.fail(IntegrationError.STALE_REVISION);
            if (!store.configure(key,c.grantedCapabilities())) return IntegrationResult.fail(IntegrationError.UNAVAILABLE);
            State s=new State(c,++sequence);
            if (c.health()==Status.RECONNECT_REQUIRED) { s.blocked=true; store.configure(key,Set.of()); }
            else health(s,Status.STALE);
            accounts.put(key,s);
        }
        reconcile(key);
        return IntegrationResult.ok(Done.DONE);
    }
    public AccountConnection account(AccountId id) {
        synchronized (guard) {
            State s=accounts.get(id);
            if (s==null) return null;
            if (s.connection.health()==Status.READY) health(s,store.health(id));
            return s.connection;
        }
    }
    public void setActive(boolean active) {
        transition(() -> { if (active) owners++; else if (owners>0) owners--; });
    }
    public void setSuspended(boolean value) { transition(() -> suspended=value); }
    public void setOnline(boolean value) { transition(() -> online=value); }
    private void transition(Runnable change) {
        List<Subscription> close=new ArrayList<>(); List<AccountId> start=List.of();
        synchronized (guard) {
            boolean before=running(); change.run(); boolean after=running();
            if (before == after) return;
            if (!after) for (var entry:accounts.entrySet()) invalidate(entry.getKey(),entry.getValue(),Status.STALE,close);
            else start=new ArrayList<>(accounts.keySet());
        }
        close.forEach(IntegrationRuntime::close);
        start.forEach(this::reconcile);
        armTimer();
    }
    private void invalidate(AccountId key, State s, Status status, List<Subscription> close) {
        s.generation=++sequence;
        if (s.subscription!=null) { close.add(s.subscription); s.subscription=null; }
        if (!s.blocked) { health(s,status); store.mark(key,status); }
    }
    private static void close(Subscription s) { try { s.close(); } catch (RuntimeException ignored) { /* local fence still holds */ } }
    public void setTarget(String targetId, long revision) {
        Objects.requireNonNull(targetId);
        List<Subscription> close=new ArrayList<>(); Attempt old;
        synchronized (guard) {
            if (target.equals(targetId) && targetRevision==revision) return;
            target=targetId; targetRevision=revision; old=attempt; attempt=null;
            for (var e:accounts.entrySet()) { invalidate(e.getKey(),e.getValue(),Status.STALE,close); store.remove(e.getKey()); }
            accounts.clear();
        }
        close.forEach(IntegrationRuntime::close);
        if (old!=null) { old.result.complete(IntegrationResult.fail(IntegrationError.WRONG_TARGET)); safe(() -> adapter.cancel(old.request.attemptId())); }
        armTimer();
    }
    public CompletionStage<IntegrationResult<AccountConnection>> connect(ConnectRequest request) {
        Attempt pending;
        try {
            if (request==null || request.attemptId()==null || !request.attemptId().matches("[A-Za-z0-9_.:-]{1,128}")
                    || request.capabilities().isEmpty()) return completed(IntegrationError.INVALID_DATA);
            // Reuse the frozen contract validators for provider, source and identifier syntax.
            for (SourceId source:request.capabilities()) IntegrationJson.validate(new SourceBinding(1,request.provider(),"pending",source,Set.of(IntegrationJson.field(source))));
        } catch (RuntimeException e) { return completed(IntegrationError.INVALID_DATA); }
        synchronized (guard) {
            if (!target.equals(request.targetId()) || targetRevision!=request.targetRevision()) return completed(IntegrationError.WRONG_TARGET);
            if (request.expiresAt()<=clock.wallMillis()) return completed(IntegrationError.EXPIRED);
            if (attempt!=null || accounts.size()>=SnapshotStore.MAX_ACCOUNTS) return completed(IntegrationError.UNAVAILABLE);
            pending=new Attempt(request,clock); attempt=pending;
        }
        safe(() -> adapter.authorize(request)).whenComplete((result,error) -> {
            IntegrationResult<AccountConnection> answer;
            synchronized (guard) {
                if (attempt!=pending) return;
                attempt=null;
                if (pending.expired(clock)) answer=IntegrationResult.fail(IntegrationError.EXPIRED);
                else if (!result.isOk()) answer=result;
                else {
                    AccountConnection c=result.value();
                    try {
                        IntegrationJson.validate(c);
                        if (!c.provider().equals(request.provider()) || !c.grantedCapabilities().equals(request.capabilities()) || c.health()!=Status.READY)
                            answer=IntegrationResult.fail(IntegrationError.INVALID_DATA);
                        else if (accounts.containsKey(id(c))) answer=IntegrationResult.fail(IntegrationError.STALE_REVISION);
                        else if (!store.configure(id(c),c.grantedCapabilities())) answer=IntegrationResult.fail(IntegrationError.UNAVAILABLE);
                        else { State s=new State(c,++sequence); health(s,Status.STALE); accounts.put(id(c),s); answer=IntegrationResult.ok(s.connection); }
                    } catch (RuntimeException invalid) { answer=IntegrationResult.fail(IntegrationError.INVALID_DATA); }
                }
            }
            pending.result.complete(answer);
            if (answer.isOk()) reconcile(id(answer.value()));
            armTimer();
        });
        armTimer(); return pending.result;
    }
    public CompletionStage<IntegrationResult<Done>> cancel(String attemptId) {
        Attempt old;
        synchronized (guard) {
            old=attempt;
            if (old==null || !old.request.attemptId().equals(attemptId)) return completed(IntegrationError.CANCELLED);
            attempt=null;
        }
        old.result.complete(IntegrationResult.fail(IntegrationError.CANCELLED)); armTimer();
        return safe(() -> adapter.cancel(attemptId));
    }
    public CompletionStage<IntegrationResult<Done>> disconnect(AccountId key) {
        State s; Subscription subscription; Attempt pending;
        synchronized (guard) {
            s=accounts.remove(key);
            if (s==null) return completed(IntegrationError.NOT_AUTHORIZED);
            s.generation=++sequence; subscription=s.subscription; s.subscription=null; store.remove(key);
            pending=attempt!=null && attempt.request.provider().equals(key.provider()) ? attempt : null;
            if (pending!=null) attempt=null;
        }
        if (subscription!=null) close(subscription);
        if (pending!=null) { pending.result.complete(IntegrationResult.fail(IntegrationError.CANCELLED)); safe(() -> adapter.cancel(pending.request.attemptId())); }
        // Local erasure is immediate even when remote revocation fails or remains pending.
        safe(() -> adapter.unsubscribe(key)); armTimer();
        return safe(() -> adapter.disconnect(key));
    }
    public CompletionStage<IntegrationResult<AccountConnection>> refresh(AccountId key) {
        State s; long generation; CompletableFuture<IntegrationResult<AccountConnection>> result;
        synchronized (guard) {
            s=accounts.get(key);
            if (s==null) return completed(IntegrationError.NOT_AUTHORIZED);
            if (s.refresh!=null) return s.refresh;
            if (!running() || s.blocked || s.busy) return completed(s.blocked ? IntegrationError.RECONNECT_REQUIRED : IntegrationError.UNAVAILABLE);
            generation=s.generation; result=new CompletableFuture<>(); s.refresh=result;
        }
        safe(() -> adapter.refresh(key)).whenComplete((reply,error) -> {
            IntegrationResult<AccountConnection> answer; boolean restart; Subscription close=null;
            synchronized (guard) {
                s.refresh=null;
                if (!current(key,s,generation)) answer=IntegrationResult.fail(IntegrationError.CANCELLED);
                else if (!reply.isOk()) { revoke(key,s); answer=IntegrationResult.fail(IntegrationError.RECONNECT_REQUIRED); }
                else {
                    answer=acceptAccount(key,s,reply.value());
                    if (!answer.isOk()) revoke(key,s);
                }
                if (s.blocked) { close=s.subscription; s.subscription=null; }
                restart=accounts.get(key)==s && running() && !s.blocked;
            }
            if (close!=null) close(close);
            result.complete(answer);
            if (restart) reconcile(key);
        });
        return result;
    }
    private IntegrationResult<AccountConnection> acceptAccount(AccountId key, State s, AccountConnection c) {
        try {
            IntegrationJson.validate(c);
            if (!id(c).equals(key) || c.health()!=Status.READY) return IntegrationResult.fail(IntegrationError.INVALID_DATA);
            s.connection=c; health(s,Status.STALE); store.configure(key,c.grantedCapabilities());
            return IntegrationResult.ok(s.connection);
        } catch (RuntimeException e) { return IntegrationResult.fail(IntegrationError.INVALID_DATA); }
    }
    // Called only inside guard. Adapter subscription cleanup happens after leaving it.
    private void revoke(AccountId key, State s) {
        s.blocked=true; s.generation=++sequence; health(s,Status.RECONNECT_REQUIRED);
        store.configure(key,Set.of());
    }
    public void reconcile(AccountId key) {
        State s; long generation;
        synchronized (guard) {
            s=accounts.get(key);
            if (s==null || !running() || s.blocked || s.busy || s.refresh!=null) return;
            s.busy=true; generation=s.generation;
        }
        safe(() -> adapter.validate(key)).thenCompose(result -> {
            Set<SourceId> sources;
            synchronized (guard) {
                if (!current(key,s,generation)) return CompletableFuture.completedFuture(false);
                if (!result.isOk()) {
                    if (result.error()==IntegrationError.NOT_AUTHORIZED || result.error()==IntegrationError.RECONNECT_REQUIRED) revoke(key,s);
                    else { health(s,Status.UNAVAILABLE); store.mark(key,Status.UNAVAILABLE); }
                    return CompletableFuture.completedFuture(false);
                }
                if (!acceptAccount(key,s,result.value()).isOk()) { revoke(key,s); return CompletableFuture.completedFuture(false); }
                sources=s.connection.grantedCapabilities();
            }
            CompletionStage<Boolean> chain=CompletableFuture.completedFuture(true);
            for (SourceId source:sources) chain=chain.thenCompose(ok -> fetch(key,s,generation,source).thenApply(fresh -> ok && fresh));
            return chain;
        }).thenCompose(fresh -> {
            Subscription previous;
            Set<SourceId> sources;
            long subscriptionGeneration;
            synchronized (guard) {
                if (!current(key,s,generation)) return CompletableFuture.completedFuture(false);
                health(s,fresh ? Status.READY : Status.UNAVAILABLE);
                sources=s.connection.grantedCapabilities();
                if (s.subscription!=null && s.subscriptionSources.equals(sources)) return CompletableFuture.completedFuture(true);
                // Invalidate already-dispatched callbacks before closing the old handle.
                subscriptionGeneration=++s.subscriptionGeneration;
                previous=s.subscription; s.subscription=null;
            }
            if (previous!=null) close(previous);
            if (sources.isEmpty()) return CompletableFuture.completedFuture(true);
            return safe(() -> adapter.subscribe(key,sources,result -> event(key,s,generation,subscriptionGeneration,result))).thenApply(result -> {
                Subscription late=null;
                synchronized (guard) {
                    if (result.isOk()) {
                        if (current(key,s,generation) && s.subscriptionGeneration==subscriptionGeneration) {
                            s.subscription=result.value(); s.subscriptionSources=sources;
                        } else late=result.value();
                    } else if (current(key,s,generation) && s.subscriptionGeneration==subscriptionGeneration) {
                        if (result.error()==IntegrationError.NOT_AUTHORIZED || result.error()==IntegrationError.RECONNECT_REQUIRED) revoke(key,s);
                        else { health(s,Status.UNAVAILABLE); store.mark(key,Status.UNAVAILABLE); }
                    }
                }
                if (late!=null) close(late);
                return true;
            });
        }).whenComplete((ignored,error) -> {
            Subscription close=null; boolean restart;
            synchronized (guard) {
                s.busy=false;
                if (s.blocked) { close=s.subscription; s.subscription=null; }
                restart=accounts.get(key)==s && running() && !s.blocked && s.generation!=generation;
            }
            if (close!=null) close(close);
            if (restart) reconcile(key);
        });
    }
    private CompletionStage<Boolean> fetch(AccountId key, State s, long generation, SourceId source) {
        synchronized (guard) { if (!current(key,s,generation)) return CompletableFuture.completedFuture(false); }
        SourceBinding b=new SourceBinding(1,key.provider(),key.accountId(),source,Set.of(IntegrationJson.field(source)));
        return safe(() -> adapter.fetchSnapshot(b)).thenApply(reply -> {
            synchronized (guard) {
                if (!current(key,s,generation)) return false;
                if (!reply.isOk()) {
                    if (reply.error()==IntegrationError.NOT_AUTHORIZED || reply.error()==IntegrationError.RECONNECT_REQUIRED) revoke(key,s);
                    else store.mark(key,Status.UNAVAILABLE);
                    return false;
                }
                if (reply.value().sourceId()!=source) { store.mark(key,Status.UNAVAILABLE); return false; }
                var accepted=store.publish(key,reply.value(),true);
                if (!accepted.isOk() && accepted.error()!=IntegrationError.STALE_REVISION) store.mark(key,Status.UNAVAILABLE);
                return accepted.isOk() && reply.value().status()==Status.READY;
            }
        });
    }
    private void event(AccountId key, State s, long generation, long subscriptionGeneration, IntegrationResult<SourceSnapshot> result) {
        Subscription close=null;
        synchronized (guard) {
            if (!current(key,s,generation) || s.subscriptionGeneration!=subscriptionGeneration) return;
            if (result==null || !result.isOk()) {
                if (result!=null && (result.error()==IntegrationError.NOT_AUTHORIZED || result.error()==IntegrationError.RECONNECT_REQUIRED)) {
                    revoke(key,s); close=s.subscription; s.subscription=null;
                } else { health(s,Status.UNAVAILABLE); store.mark(key,Status.UNAVAILABLE); }
            } else {
                var accepted=store.publish(key,result.value(),false);
                if (!accepted.isOk() && accepted.error()==IntegrationError.INVALID_DATA) { health(s,Status.UNAVAILABLE); store.mark(key,Status.UNAVAILABLE); }
            }
        }
        if (close!=null) close(close);
    }
    private void armTimer() {
        Cancellable previous; long token; boolean needed;
        synchronized (guard) {
            previous=timer; timer=null; token=++timerGeneration;
            needed=running() || attempt!=null;
        }
        if (previous!=null) previous.cancel();
        if (!needed) return;
        Cancellable next=scheduler.schedule(RECONCILE_MS,() -> tick(token));
        synchronized (guard) { if (timerGeneration==token) timer=next; else next.cancel(); }
    }
    private void tick(long token) {
        List<AccountId> keys; List<Subscription> close=new ArrayList<>(); Attempt expired=null;
        synchronized (guard) {
            if (token!=timerGeneration) return;
            timer=null;
            long wall=clock.wallMillis();
            if (wall<lastWall) for (var e:accounts.entrySet()) invalidate(e.getKey(),e.getValue(),Status.STALE,close);
            lastWall=wall;
            if (attempt!=null && attempt.expired(clock)) { expired=attempt; attempt=null; }
            keys=running() ? new ArrayList<>(accounts.keySet()) : List.of();
        }
        close.forEach(IntegrationRuntime::close);
        if (expired!=null) { Attempt old=expired; old.result.complete(IntegrationResult.fail(IntegrationError.EXPIRED)); safe(() -> adapter.cancel(old.request.attemptId())); }
        keys.forEach(this::reconcile); armTimer();
    }
    private static <T> CompletionStage<IntegrationResult<T>> completed(IntegrationError error) {
        return CompletableFuture.completedFuture(IntegrationResult.fail(error));
    }
    private static <T> CompletionStage<IntegrationResult<T>> safe(Supplier<CompletionStage<IntegrationResult<T>>> call) {
        try {
            CompletionStage<IntegrationResult<T>> stage=call.get();
            if (stage==null) return completed(IntegrationError.UNAVAILABLE);
            return stage.handle((result,error) -> error!=null || result==null ? IntegrationResult.fail(IntegrationError.UNAVAILABLE) : result);
        } catch (RuntimeException e) { return completed(IntegrationError.UNAVAILABLE); }
    }
}
