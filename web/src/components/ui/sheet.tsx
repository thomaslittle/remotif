import * as React from 'react';
import * as SheetPrimitive from '@radix-ui/react-dialog';
import { HugeiconsIcon } from '@hugeicons/react';
import { Cancel01Icon } from '@hugeicons/core-free-icons';
import { cn } from '@/lib/utils';

/**
 * Remotif's shadcn sheet. It uses the same Radix Dialog primitive and the same
 * portal/overlay/panel contract as shadcn's Sheet, but the shell classes are
 * the app's existing `.sheet-*` rules, so every call site (and the smoke suite)
 * keeps its rounded bottom drawer.
 */
const Sheet = SheetPrimitive.Root;
const SheetTrigger = SheetPrimitive.Trigger;
const SheetClose = SheetPrimitive.Close;
const SheetPortal = SheetPrimitive.Portal;

function SheetOverlay({
  className,
  ...props
}: React.ComponentProps<typeof SheetPrimitive.Overlay>) {
  return (
    <SheetPrimitive.Overlay
      data-slot="sheet-overlay"
      className={cn('sheet-scrim', className)}
      {...props}
    />
  );
}

function SheetFrame({ className, ...props }: React.ComponentProps<typeof SheetPrimitive.Content>) {
  return (
    <SheetPrimitive.Content
      data-slot="sheet-content"
      className={cn('sheet-layer', className)}
      {...props}
    />
  );
}

function SheetPanel({ className, ...props }: React.ComponentProps<'div'>) {
  return <div data-slot="sheet-panel" className={cn('sheet', className)} {...props} />;
}

function SheetHeader({ className, ...props }: React.ComponentProps<'header'>) {
  return <header data-slot="sheet-header" className={cn('sheet-head', className)} {...props} />;
}

function SheetTitle({ className, ...props }: React.ComponentProps<typeof SheetPrimitive.Title>) {
  return <SheetPrimitive.Title data-slot="sheet-title" className={cn(className)} {...props} />;
}

function SheetDescription({
  className,
  ...props
}: React.ComponentProps<typeof SheetPrimitive.Description>) {
  return (
    <SheetPrimitive.Description
      data-slot="sheet-description"
      className={cn('text-ink-muted', className)}
      {...props}
    />
  );
}

function SheetBody({ className, ...props }: React.ComponentProps<'div'>) {
  return <div data-slot="sheet-body" className={cn('sheet-body', className)} {...props} />;
}

function SheetFooter({ className, ...props }: React.ComponentProps<'div'>) {
  return <div data-slot="sheet-footer" className={cn('sheet-footer', className)} {...props} />;
}

function SheetCloseButton({ className, ...props }: React.ComponentProps<typeof SheetPrimitive.Close>) {
  return (
    <SheetPrimitive.Close
      data-slot="sheet-close"
      className={cn('icon-button', className)}
      {...props}
    >
      <HugeiconsIcon icon={Cancel01Icon} size={20} strokeWidth={1.8} />
      <span className="sr-only">Close</span>
    </SheetPrimitive.Close>
  );
}

export {
  Sheet,
  SheetTrigger,
  SheetClose,
  SheetPortal,
  SheetOverlay,
  SheetFrame,
  SheetPanel,
  SheetHeader,
  SheetTitle,
  SheetDescription,
  SheetBody,
  SheetFooter,
  SheetCloseButton,
};
