import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from 'react';
import { toast as sonnerToast } from 'sonner';
import type {
  Connection,
  Job,
  RemoteKey,
  RemoteResult,
  Status,
} from './types';
import { createTransport, messageOf, TransportError, type Transport } from './transport';

type Phase = 'boot' | 'connect' | 'ready';
export type Tone = 'info' | 'error' | 'success';

interface TvApi {
  phase: Phase;
  connection: Connection | null;
  status: Status | null;
  /** The last status read failed: the bridge is not answering. */
  linkLost: boolean;
  connecting: boolean;
  error: string | null;
  jobs: Record<string, Job>;
  client: Transport;
  connect: (connection: Connection) => Promise<boolean>;
  disconnect: () => void;
  refreshStatus: () => Promise<void>;
  scanTv: () => Promise<void>;
  sendKey: (key: RemoteKey) => Promise<RemoteResult | null>;
  /** Sonner-backed toast; the signature predates the shadcn migration. */
  toast: (message: string, tone?: Tone) => void;
  clearError: () => void;
}

const TvContext = createContext<TvApi | null>(null);

export function useTv(): TvApi {
  const value = useContext(TvContext);
  if (!value) throw new Error('useTv must be used inside TvProvider');
  return value;
}

export function TvProvider({ children }: { children: ReactNode }) {
  const [client] = useState<Transport>(() => createTransport());
  const [phase, setPhase] = useState<Phase>('boot');
  const [connection, setConnection] = useState<Connection | null>(null);
  const [status, setStatus] = useState<Status | null>(null);
  const [linkLost, setLinkLost] = useState(false);
  const [connecting, setConnecting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [jobs, setJobs] = useState<Record<string, Job>>({});

  const toast = useCallback((message: string, tone: Tone = 'info') => {
    if (tone === 'error') sonnerToast.error(message);
    else if (tone === 'success') sonnerToast.success(message);
    else sonnerToast(message);
  }, []);

  useEffect(() => {
    const saved = client.savedConnection();
    if (!saved) {
      setPhase('connect');
      return;
    }
    setConnection(saved);
    client
      .useSaved()
      .then((next) => {
        setStatus(next);
        setLinkLost(false);
        setPhase('ready');
      })
      .catch((problem: unknown) => {
        setError(messageOf(problem));
        setPhase('connect');
      });
  }, [client]);

  const refreshStatus = useCallback(async () => {
    try {
      const next = await client.status();
      setStatus(next);
      setLinkLost(false);
    } catch (problem) {
      setLinkLost(true);
      toast(messageOf(problem), 'error');
    }
  }, [client, toast]);

  const scanTv = useCallback(async () => {
    try {
      const next = await client.refresh();
      setStatus(next);
      setLinkLost(false);
    } catch (problem) {
      setLinkLost(true);
      toast(messageOf(problem), 'error');
    }
  }, [client, toast]);

  useEffect(() => {
    if (phase !== 'ready') return;
    // The socket carries changes, but a slow phone can miss a disconnect
    // while asleep. A quiet poll keeps the header honest.
    const timer = window.setInterval(() => {
      client
        .status()
        .then((next) => {
          setStatus(next);
          setLinkLost(false);
        })
        .catch((problem) => {
          if (problem instanceof TransportError && problem.code === 'unauthorized') {
            client.disconnect();
            setConnection(null);
            setStatus(null);
            setPhase('connect');
            setError(
              'This phone is no longer paired with the TV. Enter the code shown on the TV to pair again.',
            );
            return;
          }
          // The socket can die silently while the phone sleeps. Keep the
          // header honest instead of showing a stale Live/Demo label.
          setLinkLost(true);
        });
    }, 10000);
    return () => window.clearInterval(timer);
  }, [client, phase]);

  useEffect(() => {
    if (phase !== 'ready') return;
    return client.subscribe((event) => {
      if (event.type === 'status' && event.status) {
        setStatus(event.status);
        setLinkLost(false);
      }
      if (event.type === 'job' && event.job) {
        const job = event.job;
        setJobs((current) => ({ ...current, [job.id]: job }));
        if (job.state !== 'running') {
          void client.status().then(setStatus).catch(() => undefined);
        }
      }
    });
  }, [client, phase]);

  const connect = useCallback(
    async (next: Connection) => {
      setConnecting(true);
      setError(null);
      try {
        const incoming = await client.connect(next);
        setConnection(client.savedConnection() ?? next);
        setStatus(incoming);
        setPhase('ready');
        toast(
          incoming.companion
            ? `Paired with ${incoming.tv?.name ?? 'the TV'} · revision ${incoming.companion.revision}`
            : incoming.server.demo
              ? 'Demo bridge connected — TV actions are simulated.'
              : incoming.tv?.connected
                ? `Live: ${incoming.tv.name}`
                : 'Bridge connected. No TV is selected yet.',
          'success',
        );
        return true;
      } catch (problem) {
        setError(messageOf(problem));
        setPhase('connect');
        return false;
      } finally {
        setConnecting(false);
      }
    },
    [client, toast],
  );

  const disconnect = useCallback(() => {
    client.disconnect();
    setConnection(null);
    setStatus(null);
    setJobs({});
    setPhase('connect');
    setError(null);
  }, [client]);

  const sendKey = useCallback(
    async (key: RemoteKey): Promise<RemoteResult | null> => {
      try {
        const result = await client.remote(key);
        client.haptic(key === 'ok' ? 18 : 9);
        return result;
      } catch (problem) {
        toast(messageOf(problem), 'error');
        return null;
      }
    },
    [client, toast],
  );

  const clearError = useCallback(() => setError(null), []);

  const api = useMemo<TvApi>(
    () => ({
      phase,
      connection,
      status,
      linkLost,
      connecting,
      error,
      jobs,
      client,
      connect,
      disconnect,
      refreshStatus,
      scanTv,
      sendKey,
      toast,
      clearError,
    }),
    [
      phase,
      connection,
      status,
      linkLost,
      connecting,
      error,
      jobs,
      client,
      connect,
      disconnect,
      refreshStatus,
      scanTv,
      sendKey,
      toast,
      clearError,
    ],
  );

  return <TvContext.Provider value={api}>{children}</TvContext.Provider>;
}
