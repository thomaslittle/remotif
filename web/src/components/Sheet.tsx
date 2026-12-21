import { useRef, type ReactNode } from 'react';
import { cn } from '@/lib/utils';
import {
  Sheet as SheetRoot,
  SheetBody,
  SheetCloseButton,
  SheetDescription,
  SheetFooter,
  SheetFrame,
  SheetHeader,
  SheetOverlay,
  SheetPanel,
  SheetPortal,
  SheetTitle,
} from './ui/sheet';

interface SheetProps {
  open: boolean;
  title: string;
  subtitle?: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  tone?: 'default' | 'danger';
  className?: string;
}

/**
 * The app's bottom sheet, composed from the shadcn sheet primitives. It keeps
 * focus trapping, scroll locking, Escape/outside dismissal and ARIA wiring
 * while staying visually identical to the previous sheet.
 */
export function Sheet({
  open,
  title,
  subtitle,
  onClose,
  children,
  footer,
  tone = 'default',
  className = '',
}: SheetProps) {
  const panel = useRef<HTMLDivElement | null>(null);
  return (
    <SheetRoot
      open={open}
      onOpenChange={(next) => {
        if (!next) onClose();
      }}
    >
      <SheetPortal>
        <SheetOverlay />
        <SheetFrame
          onOpenAutoFocus={(event) => {
            // Focus the sheet itself so screen readers start at the title and the close button does
            // not open with a focus ring; Tab still reaches every control inside the trap.
            event.preventDefault();
            panel.current?.focus();
          }}
        >
          <SheetPanel ref={panel} tabIndex={-1} className={cn(tone === 'danger' && 'is-danger', className)}>
            <div className="sheet-grip" aria-hidden="true" />
            <SheetHeader>
              <div>
                <SheetTitle className="sheet-title">{title}</SheetTitle>
                {subtitle ? (
                  <SheetDescription className="sheet-subtitle">{subtitle}</SheetDescription>
                ) : (
                  <SheetDescription className="sr-only">{title}</SheetDescription>
                )}
              </div>
              <SheetCloseButton aria-label="Close" />
            </SheetHeader>
            <SheetBody>{children}</SheetBody>
            {footer && <SheetFooter>{footer}</SheetFooter>}
          </SheetPanel>
        </SheetFrame>
      </SheetPortal>
    </SheetRoot>
  );
}
