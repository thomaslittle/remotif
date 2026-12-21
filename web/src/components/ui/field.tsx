import * as React from 'react';
import { cn } from '@/lib/utils';
import { Label } from './label';

/**
 * shadcn Field primitives: a small grid that pairs a label, a control and
 * optional hint/error text. The spacing matches the app's `.field` rule.
 */
function Field({ className, ...props }: React.ComponentProps<'div'>) {
  return (
    <div
      data-slot="field"
      className={cn('grid gap-[7px] text-[11.5px] text-ink-muted', className)}
      {...props}
    />
  );
}

function FieldGroup({ className, ...props }: React.ComponentProps<'div'>) {
  return <div data-slot="field-group" className={cn('grid gap-4', className)} {...props} />;
}

function FieldLabel({ className, ...props }: React.ComponentProps<typeof Label>) {
  return <Label data-slot="field-label" className={cn('leading-none', className)} {...props} />;
}

function FieldDescription({ className, ...props }: React.ComponentProps<'p'>) {
  return (
    <p
      data-slot="field-description"
      className={cn('text-[11px] leading-[1.45] text-ink-muted', className)}
      {...props}
    />
  );
}

function FieldError({ className, ...props }: React.ComponentProps<'p'>) {
  return (
    <p
      role="alert"
      data-slot="field-error"
      className={cn('text-[11.5px] font-medium text-destructive', className)}
      {...props}
    />
  );
}

function FieldContent({ className, ...props }: React.ComponentProps<'div'>) {
  return <div data-slot="field-content" className={cn('grid gap-1', className)} {...props} />;
}

export { Field, FieldGroup, FieldLabel, FieldDescription, FieldError, FieldContent };
