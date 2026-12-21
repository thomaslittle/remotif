import type { ReactNode } from 'react';
import { cn } from '@/lib/utils';

/**
 * One visual language for where a design (or a change) lives. Used by Home, Designs and the
 * editor so "on the TV", "saved on this phone" and "not saved" never look alike.
 *
 * - `tv`     filled sage dot: what the TV is showing / has applied
 * - `saved`  outline dot: stored on this phone, not applied
 * - `draft`  amber ring: unsaved edits in the editor
 * - `tvdraft` outline amber: a draft stored on the TV, not applied
 * - `demo`   dashed: simulated data, nothing reaches a TV
 * - `muted`  plain information
 */
export type StateKind = 'tv' | 'saved' | 'draft' | 'tvdraft' | 'demo' | 'muted' | 'warn';

export function StateChip({
  kind,
  children,
  className,
  title,
}: {
  kind: StateKind;
  children: ReactNode;
  className?: string;
  title?: string;
}) {
  return (
    <span className={cn('state-chip', `is-${kind}`, className)} title={title}>
      <i aria-hidden="true" />
      <span>{children}</span>
    </span>
  );
}
