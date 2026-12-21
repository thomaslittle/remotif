// Shared local-ai-kit model discovery for the Motif surfaces (the full Motif screen and the
// global design dock). The cache key matches the Motif screen so both read the same copy.

import { useCallback, useEffect, useMemo, useState } from 'react';
import type { Connection, MotifModel, MotifModelsResponse } from './types';
import { useTv } from './store';
import { messageOf } from './transport';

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

export function readModelCache(connection: Connection | null): CachedModels | null {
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

export function writeModelCache(connection: Connection | null, models: MotifModelsResponse): void {
  const key = modelCacheKey(connection);
  if (!key) return;
  try {
    localStorage.setItem(key, JSON.stringify({ at: Date.now(), models }));
  } catch {
    // Private mode or quota: the live result still renders for this session.
  }
}

export function allModels(models: MotifModelsResponse | null): MotifModel[] {
  return models?.providers.flatMap((provider) => provider.models) ?? [];
}

/** First free eligible route, else first free route. Never a metered route by default. */
export function preferredModel(models: MotifModelsResponse | null): MotifModel | null {
  const all = allModels(models);
  return all.find((model) => !model.paid && model.eligible) ?? all.find((model) => !model.paid) ?? null;
}

export function useMotifModels() {
  const { client, connection } = useTv();
  const cached = useMemo(() => readModelCache(connection), [connection]);
  const [models, setModels] = useState<MotifModelsResponse | null>(() => cached?.models ?? null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(() => !cached);

  const load = useCallback(
    async (refresh = false) => {
      if (!connection) return;
      setLoading(true);
      setError(null);
      try {
        const next = await client.motifModels(false, refresh);
        setModels(next);
        writeModelCache(connection, next);
      } catch (problem) {
        setError(messageOf(problem));
      } finally {
        setLoading(false);
      }
    },
    [client, connection],
  );

  useEffect(() => {
    if (!connection) return;
    const current = readModelCache(connection);
    setModels(current?.models ?? null);
    setLoading(!current);
    if (!current) {
      void load(false);
    } else if (Date.now() - current.at > MODEL_CACHE_TTL) {
      void load(true);
    }
  }, [connection, load]);

  return { models, error, loading, load };
}
