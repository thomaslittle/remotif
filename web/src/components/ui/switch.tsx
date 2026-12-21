import * as React from 'react';
import * as SwitchPrimitive from '@radix-ui/react-switch';
import { cn } from '@/lib/utils';

/**
 * Remotif switch. The track and thumb are the existing `.toggle` elements, so
 * the control keeps its 44×27 warm-amber look; Radix supplies the switch
 * semantics, keyboard support and `data-state` that styles.css keys off.
 */
function Switch({ className, ...props }: React.ComponentProps<typeof SwitchPrimitive.Root>) {
  return (
    <SwitchPrimitive.Root
      data-slot="switch"
      className={cn('toggle', className)}
      {...props}
    >
      <span className="toggle-track" aria-hidden="true">
        <span className="toggle-thumb" />
      </span>
    </SwitchPrimitive.Root>
  );
}

export { Switch };
