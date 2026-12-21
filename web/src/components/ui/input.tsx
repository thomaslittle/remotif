import * as React from 'react';
import { cn } from '@/lib/utils';

function Input({ className, type, ...props }: React.ComponentProps<'input'>) {
  return (
    <input
      type={type}
      data-slot="input"
      className={cn(
        'w-full min-h-[46px] rounded-[13px] border border-line bg-surface px-[13px] text-[16px] text-ink outline-none transition-[border-color,box-shadow] placeholder:text-ink-muted focus-visible:border-[var(--field-border-focus)] focus-visible:ring-[3px] focus-visible:ring-[var(--field-ring)] disabled:cursor-not-allowed disabled:opacity-50',
        className,
      )}
      {...props}
    />
  );
}

function Textarea({ className, ...props }: React.ComponentProps<'textarea'>) {
  return (
    <textarea
      data-slot="textarea"
      className={cn(
        'w-full min-h-[46px] rounded-[13px] border border-line bg-surface px-[13px] py-0 text-[16px] leading-[1.45] text-ink outline-none transition-[border-color,box-shadow] placeholder:text-ink-muted focus-visible:border-[var(--field-border-focus)] focus-visible:ring-[3px] focus-visible:ring-[var(--field-ring)] disabled:cursor-not-allowed disabled:opacity-50',
        className,
      )}
      {...props}
    />
  );
}

export { Input, Textarea };
