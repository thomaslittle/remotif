package com.gathin.tvhome.integrations;

import com.gathin.tvhome.core.integrations.*;
import java.util.Set;
import java.util.concurrent.CompletionStage;
import java.util.function.Consumer;

/** TV-internal provider boundary. No credentials or provider response bodies may cross it.
 * Methods must return promptly. Adapters own credential-side cancellation/generation fencing,
 * serialize rotating refresh tokens, and must never install credentials after cancel/disconnect.
 * Subscription.close and unsubscribe must synchronously stop local delivery without blocking I/O.
 */
public interface ProviderAdapter {
    record AccountId(String provider, String accountId) {}
    record ConnectRequest(String attemptId, String provider, Set<SourceId> capabilities,
                          String targetId, long targetRevision, long expiresAt) {
        public ConnectRequest { capabilities = Set.copyOf(capabilities); }
    }
    enum Done { DONE }
    interface Subscription extends AutoCloseable { @Override void close(); }

    CompletionStage<IntegrationResult<AccountConnection>> authorize(ConnectRequest request);
    CompletionStage<IntegrationResult<Done>> cancel(String attemptId);
    CompletionStage<IntegrationResult<AccountConnection>> validate(AccountId account);
    CompletionStage<IntegrationResult<AccountConnection>> refresh(AccountId account);
    CompletionStage<IntegrationResult<SourceSnapshot>> fetchSnapshot(SourceBinding binding);
    // A late successful subscription is closed by the runtime; a callback is never authority.
    CompletionStage<IntegrationResult<Subscription>> subscribe(AccountId account, Set<SourceId> sources,
            Consumer<IntegrationResult<SourceSnapshot>> listener);
    CompletionStage<IntegrationResult<Done>> unsubscribe(AccountId account);
    CompletionStage<IntegrationResult<Done>> disconnect(AccountId account);
}
