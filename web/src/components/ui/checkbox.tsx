import * as React from 'react';
import * as CheckboxPrimitive from '@radix-ui/react-checkbox';
import { HugeiconsIcon } from '@hugeicons/react';
import { TickIcon } from '@hugeicons/core-free-icons';
import { cn } from '@/lib/utils';

function Checkbox({ className, ...props }: React.ComponentProps<typeof CheckboxPrimitive.Root>) {
  return (
    <CheckboxPrimitive.Root
      data-slot="checkbox"
      className={cn(
        'peer grid size-[22px] shrink-0 place-items-center rounded-[7px] border border-line-strong bg-surface text-on-amber outline-none transition-[background-color,border-color,box-shadow] data-[state=checked]:border-transparent data-[state=checked]:bg-amber-fill focus-visible:ring-[3px] focus-visible:ring-[var(--field-ring)] disabled:cursor-not-allowed disabled:opacity-40',
        className,
      )}
      {...props}
    >
      <CheckboxPrimitive.Indicator
        data-slot="checkbox-indicator"
        className="grid place-items-center text-current"
      >
        <HugeiconsIcon icon={TickIcon} size={14} strokeWidth={2.4} />
      </CheckboxPrimitive.Indicator>
    </CheckboxPrimitive.Root>
  );
}

export { Checkbox };
