import type { Job } from './types';
import type { Transport } from './transport';

/** Polls a bridge job until it settles. TV work is not instant. */
export async function waitForJob(
  client: Transport,
  id: string,
  onUpdate?: (job: Job) => void,
  timeoutMs = 240000,
): Promise<Job> {
  const start = Date.now();
  let job = await client.job(id);
  onUpdate?.(job);
  while (job.state === 'running' && Date.now() - start < timeoutMs) {
    await sleep(900);
    job = await client.job(id);
    onUpdate?.(job);
  }
  if (job.state === 'running') {
    throw new Error('This is taking longer than expected. Watch the TV; the bridge keeps working.');
  }
  return job;
}

export function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}
