import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Icon } from '../components/Icon';
import { MotifMark } from '../components/MotifMark';
import { Sheet } from '../components/Sheet';
import { Spinner } from '../components/AsyncState';
import { Button } from '../components/ui/button';
import { Input, Textarea } from '../components/ui/input';
import { useTv } from '../lib/store';
import { waitForJob } from '../lib/jobs';
import { messageOf } from '../lib/transport';
import type {
  Connection,
  Job,
  MotifModel,
  MotifModelsResponse,
  MotifThread,
  MotifThreadSummary,
  Screen,
} from '../lib/types';

const MODEL_CACHE_TTL = 10 * 60 * 1000;
const MODEL_CACHE_PREFIX = 'remotif.motif.models.v1:';

interface CachedModels {
  at: number;
  models: MotifModelsResponse;
}

function modelCacheKey(connection: Connection | null): string | null {
  if (!connection) return null;
  return `${MODEL_CACHE_PREFIX}${connection.baseUrl}:${connection.token}`;
}

function readModelCache(connection: Connection | null): CachedModels | null {
  const key = modelCacheKey(connection);
  if (!key) return null;
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as CachedModels;
    if (!parsed || !Number.isFinite(parsed.at) || !parsed.models || !Array.isArray(parsed.models.providers)) {
      return null;
    }
    return parsed;
  } catch {
    return null;
  }
}

function writeModelCache(connection: Connection | null, models: MotifModelsResponse): void {
  const key = modelCacheKey(connection);
  if (!key) return;
  try {
    localStorage.setItem(key, JSON.stringify({ at: Date.now(), models }));
  } catch {
    // Private mode or quota: the live result still renders for this session.
  }
}

export function MotifScreen({ onNavigate }: { onNavigate: (screen: Screen) => void }) {
  const { client, toast, connection } = useTv();
  const cached = useMemo(() => readModelCache(connection), [connection]);
  const [models, setModels] = useState<MotifModelsResponse | null>(() => cached?.models ?? null);
  const [modelsError, setModelsError] = useState<string | null>(null);
  const [loadingModels, setLoadingModels] = useState(() => !cached);
  const [refreshing, setRefreshing] = useState(false);
  const [designContext, setDesignContext] = useState<{ name: string | null; supported: boolean } | null>(
    null,
  );
  const [search, setSearch] = useState('');
  const [threads, setThreads] = useState<MotifThreadSummary[]>([]);
  const [thread, setThread] = useState<MotifThread | null>(null);
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const [consentModel, setConsentModel] = useState<MotifModel | null>(null);
  const consented = useRef<Set<string>>(new Set());
  const [text, setText] = useState('');
  const [busy, setBusy] = useState(false);
  const [streaming, setStreaming] = useState('');
  const [statusLine, setStatusLine] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [job, setJob] = useState<Job | null>(null);
  const [threadsOpen, setThreadsOpen] = useState(false);
  const [modelsOpen, setModelsOpen] = useState(false);
  const activeId = useRef<string | null>(null);
  const bottom = useRef<HTMLDivElement | null>(null);
  const follow = useRef(true);

  const loadModels = useCallback(
    async (refresh = false, background = false) => {
      if (!connection) return;
      if (background) setRefreshing(true);
      else setLoadingModels(true);
      setModelsError(null);
      try {
        // Discovery never asks for a paid fallback. Every detected route is
        // still returned, so the picker can show all 155 by default.
        const next = await client.motifModels(false, refresh);
        setModels(next);
        writeModelCache(connection, next);
        setSelectedKey((current) => {
          const all = next.providers.flatMap((p) => p.models);
          if (current && all.some((model) => model.key === current)) {
            return current;
          }
          // Never auto-select a metered or declared route. If every detected
          // route is paid, leave the choice to the person.
          const firstFree =
            all.find((model) => !model.paid && model.eligible) ??
            all.find((model) => !model.paid);
          return firstFree?.key ?? null;
        });
      } catch (problem) {
        setModelsError(messageOf(problem));
      } finally {
        setLoadingModels(false);
        setRefreshing(false);
      }
    },
    [client, connection],
  );

  useEffect(() => {
    if (!connection) return;
    const current = readModelCache(connection);
    setModels(current?.models ?? null);
    setLoadingModels(!current);
    if (!current) {
      void loadModels(false, false);
    } else if (Date.now() - current.at > MODEL_CACHE_TTL) {
      void loadModels(false, true);
    }
  }, [connection, loadModels]);

  const loadThreads = useCallback(async () => {
    try {
      const next = await client.motifThreads();
      setThreads(next.threads);
      if (!activeId.current && next.threads.length > 0) {
        activeId.current = next.threads[0].id;
        const loaded = await client.motifThread(next.threads[0].id);
        setThread(loaded.thread);
      }
    } catch (problem) {
      setError(messageOf(problem));
    }
  }, [client]);

  // Best-effort active design context. Never blocks the chat; a failure just hides the line.
  useEffect(() => {
    if (!connection) return;
    let cancelled = false;
    client
      .designs(false)
      .then((next) => {
        if (cancelled) return;
        setDesignContext({
          name: next.design.active?.name ?? next.design.active?.id ?? null,
          supported: Boolean(next.design.supported),
        });
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [client, connection]);

  useEffect(() => {
    if (!models || selectedKey) return;
    const all = models.providers.flatMap((provider) => provider.models);
    const firstFree =
      all.find((model) => !model.paid && model.eligible) ??
      all.find((model) => !model.paid);
    if (firstFree) setSelectedKey(firstFree.key);
  }, [models, selectedKey]);

  useEffect(() => {
    void loadThreads();
  }, [loadThreads]);

  const loadThread = async (id?: string) => {
    const target = id ?? activeId.current;
    if (!target) return;
    try {
      const next = await client.motifThread(target);
      activeId.current = next.thread.id;
      setThread(next.thread);
      const savedKey = next.thread.model?.key;
      const savedChoice = savedKey
        ? models?.providers.flatMap((provider) => provider.models).find((m) => m.key === savedKey)
        : undefined;
      // Restoring a conversation's model is convenient, but a metered route is
      // never auto-selected just because it was used before.
      if (savedChoice && !savedChoice.paid) setSelectedKey(savedChoice.key);
      // Keep any provider error from the turn visible; sending or switching clears it.
    } catch (problem) {
      setError(messageOf(problem));
    }
  };

  useEffect(() => {
    return client.subscribe((event) => {
      if (event.type !== 'motif' || event.thread_id !== activeId.current) return;
      if (event.delta) {
        setStreaming((current) => current + event.delta);
        setStatusLine(null);
      }
      if (event.message) setStatusLine(event.message);
      if (event.error && event.message) setError(event.message);
      if (event.done) {
        setStreaming('');
        setStatusLine(null);
        setBusy(false);
        void loadThread(event.thread_id ?? undefined);
        void loadThreads();
      }
    });
  }, [client, loadThreads]);

  const newThread = async () => {
    if (busy) return;
    try {
      const next = await client.motifNewThread();
      activeId.current = next.thread.id;
      setThread(next.thread);
      setStreaming('');
      setStatusLine(null);
      setError(null);
      setThreadsOpen(false);
      await loadThreads();
    } catch (problem) {
      toast(messageOf(problem), 'error');
    }
  };

  const switchThread = async (id: string) => {
    if (busy) {
      toast('Wait for Motif to finish, or stop the turn first.', 'info');
      return;
    }
    await loadThread(id);
    setThreadsOpen(false);
    setStreaming('');
    setStatusLine(null);
    setError(null);
  };

  const settle = async () => {
    if (!thread || busy) return;
    try {
      const next = await client.motifUpdateThread(thread.id, { settled: !thread.settled });
      setThread(next.thread);
      await loadThreads();
      toast(next.thread.settled ? 'Conversation settled' : 'Conversation reopened', 'success');
    } catch (problem) {
      toast(messageOf(problem), 'error');
    }
  };

  const send = async (meteredConsent = false) => {
    const prompt = text.trim();
    if (!prompt || busy) return;
    if (!selectedKey) {
      toast('Choose a model first.', 'info');
      setModelsOpen(true);
      return;
    }
    const model =
      models?.providers
        .flatMap((provider) => provider.models)
        .find((candidate) => candidate.key === selectedKey) ?? null;
    if (!model) {
      toast('Choose a model first.', 'info');
      setModelsOpen(true);
      return;
    }
    if (model.paid && !meteredConsent && !consented.current.has(model.key)) {
      setConsentModel(model);
      return;
    }
    setError(null);
    setStatusLine('Sending…');
    setStreaming('');
    setBusy(true);
    follow.current = true;
    try {
      let target = thread;
      if (!target) {
        const created = await client.motifNewThread();
        target = created.thread;
        activeId.current = target.id;
        setThread(target);
      }
      if (target.settled) {
        await client.motifUpdateThread(target.id, { settled: false });
      }
      const optimistic = {
        role: 'user' as const,
        text: prompt,
        at_ms: Date.now(),
      };
      setThread((current) =>
        current && current.id === target!.id
          ? { ...current, messages: [...current.messages, optimistic] }
          : current,
      );
      setText('');
      const started = await client.motifSend(target.id, prompt, selectedKey, model.paid);
      setJob(started);
      const done = await waitForJob(client, started.id, setJob, 600000);
      if (done.state === 'error') {
        setError(done.error ?? 'Motif could not finish.');
      }
      setStreaming('');
      setStatusLine(null);
      setBusy(false);
      await loadThread(target.id);
      await loadThreads();
    } catch (problem) {
      setBusy(false);
      setStreaming('');
      setStatusLine(null);
      setError(messageOf(problem));
    }
  };

  const confirmMeteredSend = () => {
    if (!consentModel) return;
    consented.current.add(consentModel.key);
    setConsentModel(null);
    void send(true);
  };

  const stop = async () => {
    if (!thread) return;
    try {
      setStatusLine('Stopping…');
      await client.motifStop(thread.id);
    } catch (problem) {
      toast(messageOf(problem), 'error');
    }
  };

  useEffect(() => {
    if (!follow.current) return;
    bottom.current?.scrollIntoView({ block: 'end' });
  }, [thread?.messages.length, streaming]);

  const activeModel = useMemo(
    () =>
      models?.providers
        .flatMap((provider) => provider.models)
        .find((model) => model.key === selectedKey) ?? null,
    [models, selectedKey],
  );

  const grouped = useMemo(() => {
    const term = search.trim().toLowerCase();
    return (models?.providers ?? [])
      .map((provider) => ({
        ...provider,
        models: provider.models.filter(
          (model) =>
            !term ||
            model.name.toLowerCase().includes(term) ||
            provider.label.toLowerCase().includes(term) ||
            (model.connection ?? '').toLowerCase().includes(term),
        ),
      }))
      .filter((provider) => provider.models.length > 0);
  }, [models, search]);

  const disabled = !selectedKey || busy;

  return (
    <div className="screen screen-motif">
      <header className="motif-head">
        <div>
          <h1 className="screen-title">Motif</h1>
          <p className="sub">
            Talk a change through with the model you choose. Chat never writes to the TV; every change is
            previewed and confirmed where it happens.
          </p>
        </div>
        <div className="motif-head-actions">
          <button type="button" className="icon-button" onClick={() => setThreadsOpen(true)} aria-label="Conversations" title="Conversations">
            <Icon name="menu" size={20} />
          </button>
          <button type="button" className="icon-button" onClick={() => void newThread()} aria-label="New conversation" title="New conversation">
            <Icon name="pencil" size={19} />
          </button>
        </div>
      </header>

      <div className="motif-model-bar">
        <button type="button" className="model-pill" onClick={() => setModelsOpen(true)}>
          <span className={`model-dot ${activeModel?.eligible ? 'is-ready' : ''}`} aria-hidden="true" />
          <span>
            <strong>{activeModel?.name ?? (loadingModels ? 'Finding models.' : 'Choose a model')}</strong>
            <em>
              {activeModel
                ? `${activeModel.connection ?? activeModel.reason}${
                    activeModel.declared
                      ? ' · declared billing'
                      : activeModel.paid
                        ? ' · metered'
                        : ''
                  }`
                : 'local-ai-kit'}
            </em>
          </span>
          <Icon name="chevron" size={15} />
        </button>
        <button
          type="button"
          className="link-button"
          onClick={() => void loadModels(true, Boolean(models))}
          disabled={loadingModels || refreshing}
        >
          {loadingModels || refreshing ? <Spinner size={14} /> : <Icon name="refresh" size={14} />}
          {refreshing ? 'Refreshing' : 'Refresh'}
        </button>
      </div>
      {designContext && (
        <div className="motif-design-context">
          <MotifMark size={15} />
          <span>
            {!designContext.supported
              ? 'Remotif Home 5 is not installed on this TV.'
              : designContext.name
                ? (
                    <>
                      On your TV: <strong>{designContext.name}</strong>
                    </>
                  )
                : 'Classic Home on your TV'}
          </span>
          <em>To draft a design change, use the Motif composer in the top bar</em>
        </div>
      )}

      {modelsError && !models && (
        <div className="motif-error">
          <Icon name="alert" size={18} />
          <div>
            <strong>Motif is unavailable</strong>
            <p>{modelsError}</p>
            <p className="settings-note">
              The bridge reads the official local-ai-kit helper. Start or install it on the
              computer, sign in to a provider there, then refresh. No model is contacted until you
              choose one.
            </p>
          </div>
        </div>
      )}
      {modelsError && models && (
        <div className="motif-error is-inline">
          <Icon name="alert" size={17} />
          <p>Could not refresh the catalog; using the saved copy. {modelsError}</p>
        </div>
      )}

      <div className="motif-thread-title">
        <div>
          <span>{thread?.title ?? 'New conversation'}</span>
          <em>
            {thread
              ? `${thread.messages.length} message${thread.messages.length === 1 ? '' : 's'}${thread.settled ? ' · settled' : ''}`
              : 'Nothing sent yet'}
          </em>
        </div>
        {thread && (
          <button type="button" className="link-button" onClick={() => void settle()} disabled={busy}>
            {thread.settled ? 'Reopen' : 'Settle'}
          </button>
        )}
      </div>

      <section className="motif-transcript" aria-live="polite">
        {!thread || thread.messages.length === 0 ? (
          <div className="motif-empty">
            <h2>
              <MotifMark size={20} />
              Ask Motif anything.
            </h2>
            <p>
              It can explain, plan and draft. It cannot change the TV from this chat. To change the
              dashboard, open the Motif button in the top bar (Ctrl+J / ⌘J): draft an edit to the
              active design or a whole new one, preview it, then confirm. Apply other changes in
              Designs, Home layout or Clean up, where every write is previewed and confirmed.
            </p>
            <div className="motif-suggestions">
              <button type="button" onClick={() => setText('Explain what a launcher design changes on my TV.')}>
                What does a design change?
              </button>
              <button type="button" onClick={() => setText('Compare Broadsheet and Ma for a bright living room.')}>
                Compare two designs
              </button>
              <button type="button" onClick={() => setText('Which cleanup categories are safest to start with?')}>
                Where should I start cleaning?
              </button>
            </div>
          </div>
        ) : (
          thread.messages.map((message, index) => (
            <article key={`${message.at_ms}-${index}`} className={`motif-message is-${message.role}`}>
              <span className="motif-role">{message.role === 'user' ? 'You' : 'Motif'}</span>
              <div className="motif-bubble">{message.text}</div>
              {message.role === 'assistant' && message.model && (
                <span className="motif-model-note">{message.model} · text reply</span>
              )}
            </article>
          ))
        )}
        {streaming && (
          <article className="motif-message is-assistant is-streaming">
            <span className="motif-role">Motif</span>
            <div className="motif-bubble">{streaming}</div>
          </article>
        )}
        <div ref={bottom} />
      </section>

      <div className="motif-composer">
        {statusLine && (
          <div className="motif-status">
            {busy && <Spinner size={15} />}
            <span>{statusLine}</span>
            {busy && thread && (
              <button type="button" className="link-button" onClick={() => void stop()}>
                Stop
              </button>
            )}
          </div>
        )}
        {error && (
          <div className="motif-error is-inline">
            <Icon name="alert" size={17} />
            <p>{error}</p>
          </div>
        )}
        <Textarea
          className="motif-input"
          value={text}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
              event.preventDefault();
              void send();
            }
          }}
          placeholder="Ask about your TV, a design or cleanup"
          rows={3}
          maxLength={16000}
          disabled={busy || (!models && Boolean(modelsError))}
        />
        <div className="motif-composer-foot">
          <span className="motif-disclaimer">
            <span className="motif-shortcut">Ctrl+Enter sends. </span>
            Text reply only. Apply changes in{' '}
            <button type="button" onClick={() => onNavigate('designs')}>
              Designs
            </button>
            ,{' '}
            <button type="button" onClick={() => onNavigate('home-layout')}>
              Home
            </button>{' '}
            or{' '}
            <button type="button" onClick={() => onNavigate('cleanup')}>
              Clean up
            </button>
            .
          </span>
          <Button variant="primary" size="sm" className="motif-send"
            type="button"
            onClick={() => void send()}
            disabled={disabled || !text.trim()}
          >
            {busy ? <Spinner size={16} /> : <Icon name="chevron" size={16} />}
            Send
          </Button>
        </div>
      </div>

      <p className="home-foot">
        {connection
          ? 'Conversations stay in the bridge data folder on this computer. Provider credentials stay in local-ai-kit.'
          : 'Connect to the bridge to use Motif.'}
      </p>

      <Sheet
        open={threadsOpen}
        onClose={() => setThreadsOpen(false)}
        title="Conversations"
        subtitle="Stored on the bridge computer"
        footer={
          <Button variant="primary" type="button" onClick={() => void newThread()}>
            <MotifMark size={16} />
            New conversation
          </Button>
        }
      >
        <div className="thread-list">
          {threads.length === 0 && <p className="settings-copy">No conversations yet.</p>}
          {threads.map((item) => (
            <button
              key={item.id}
              type="button"
              className={`thread-item ${item.id === thread?.id ? 'is-active' : ''}`}
              onClick={() => void switchThread(item.id)}
            >
              <span>
                <strong>{item.title}</strong>
                <em>{item.preview ?? `${item.messages} messages`}</em>
              </span>
              {item.settled && <span className="thread-settled">Settled</span>}
            </button>
          ))}
        </div>
      </Sheet>

      <Sheet
        open={modelsOpen}
        onClose={() => setModelsOpen(false)}
        title="Choose a model"
        subtitle="Detected local-ai-kit routes, grouped by provider"
        footer={
          <p className="settings-note">
            Every detected model is shown and selectable. Metered or declared routes ask for
            confirmation before the first send; nothing is auto-selected.
          </p>
        }
      >
        <label className="search-field">
          <Icon name="search" size={16} />
          <Input
            className="border-0 bg-transparent px-0 focus-visible:ring-0"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
            placeholder="Search models or providers"
            aria-label="Search models or providers"
          />
        </label>
        {loadingModels && (
          <div className="settings-inline-loading">
            <Spinner size={16} /> Asking local-ai-kit…
          </div>
        )}
        {refreshing && !loadingModels && (
          <p className="settings-note">Refreshing models in the background…</p>
        )}
        {!loadingModels && grouped.length === 0 && (
          <p className="settings-copy">
            {modelsError
              ? 'No models are reachable. Start local-ai-kit on the computer and refresh.'
              : 'No models match that search.'}
          </p>
        )}
        {grouped.map((provider) => (
          <section key={provider.id} className="provider-group">
            <div className="provider-head">
              <strong>{provider.label}</strong>
              <span>{provider.models.filter((model) => model.eligible).length} ready</span>
            </div>
            {provider.models.map((model) => (
              <button
                key={model.key}
                type="button"
                className={`model-row ${model.key === selectedKey ? 'is-active' : ''}`}
                onClick={() => {
                  setSelectedKey(model.key);
                  setModelsOpen(false);
                }}
              >
                <span>
                  <strong>{model.name}</strong>
                  <em>
                    {model.connection ?? 'Connection'}
                    {model.declared
                      ? ' · declared billing'
                      : model.paid
                        ? ' · metered'
                        : ''}
                  </em>
                </span>
                <span
                  className={`model-state ${
                    model.eligible && !model.paid && !model.declared ? 'is-ready' : ''
                  }`}
                >
                  {routeNote(model)}
                </span>
              </button>
            ))}
          </section>
        ))}
        {models?.notices?.length ? (
          <div className="motif-notices">
            {models.notices.map((notice) => (
              <p key={notice}>{notice}</p>
            ))}
          </div>
        ) : null}
      </Sheet>
      <Sheet
        open={Boolean(consentModel)}
        onClose={() => setConsentModel(null)}
        title="Send with a metered route?"
        subtitle={
          consentModel
            ? `${consentModel.name}${consentModel.connection ? ` · ${consentModel.connection}` : ''}`
            : undefined
        }
        footer={
          <>
            <Button variant="secondary" type="button" onClick={() => setConsentModel(null)}>
              Not now
            </Button>
            <Button variant="primary" type="button" onClick={confirmMeteredSend}>
              <Icon name="chevron" size={16} />
              Send metered
            </Button>
          </>
        }
      >
        <p className="sheet-copy">
          {consentModel?.declared
            ? 'This route is declared as part of your subscription because the provider did not report billing. '
            : 'The provider meters this route. '}
          This send will carry explicit paid consent for this route only. Nothing is
          auto-selected or auto-charged, and this confirmation is remembered for this browser
          session.
        </p>
        <p className="settings-note">
          The provider may still reject the turn (for example, an expired sign-in). Its own error
          will be shown in the conversation.
        </p>
      </Sheet>
    </div>
  );
}

function routeNote(model: MotifModel): string {
  const notes: string[] = [];
  if (!model.host_tools) notes.push('Chat only');
  if (model.declared) notes.push('Billing declared');
  else if (model.paid) notes.push('Metered · may need consent');
  if (!model.eligible) notes.push(model.reason || 'Not verified');
  if (notes.length === 0) notes.push('Ready');
  return notes.join(' · ');
}
