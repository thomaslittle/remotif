import * as React from 'react';
import { Slot } from '@radix-ui/react-slot';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from '@/lib/utils';

/**
 * Remotif button. The variants mirror the app's existing `.button`
 * (`is-primary`, `is-quiet`, `is-danger`, `is-small`, `is-large`) so migrating
 * a call site keeps the warm, rounded art direction untouched.
 */
const buttonVariants = cva(
  'inline-flex select-none items-center justify-center gap-2 rounded-[15px] border border-line bg-surface text-[15px] font-medium text-ink transition-[transform,background-color,border-color,box-shadow] active:scale-[0.985] disabled:pointer-events-none disabled:opacity-50 [&_svg]:shrink-0',
  {
    variants: {
      variant: {
        default:
          'border-transparent bg-primary font-semibold text-primary-foreground shadow-[0_12px_32px_-18px_var(--primary)]',
        primary:
          'border-transparent bg-primary font-semibold text-primary-foreground shadow-[0_12px_32px_-18px_var(--primary)]',
        secondary: 'border-line bg-transparent text-ink-soft',
        outline: 'border-line bg-transparent text-ink-soft',
        quiet: 'border-line bg-transparent text-ink-soft',
        ghost: 'border-transparent bg-transparent text-ink-soft',
        danger: 'border-transparent bg-destructive text-destructive-foreground',
        link: 'gap-1 border-transparent bg-transparent p-0 text-[12.5px] font-medium text-primary',
      },
      size: {
        default: 'min-h-[50px] px-5',
        sm: 'min-h-[44px] rounded-[12px] px-[14px] text-[14px]',
        lg: 'min-h-[56px] rounded-[17px] px-5 text-base',
        icon: 'size-[44px] rounded-full p-0',
        none: '',
      },
    },
    defaultVariants: {
      variant: 'secondary',
      size: 'default',
    },
  },
);

function Button({
  className,
  variant,
  size,
  asChild = false,
  ...props
}: React.ComponentProps<'button'> &
  VariantProps<typeof buttonVariants> & {
    asChild?: boolean;
  }) {
  const Comp = asChild ? Slot : 'button';
  return (
    <Comp
      data-slot="button"
      className={cn(buttonVariants({ variant, size }), className)}
      {...props}
    />
  );
}

export { Button, buttonVariants };
