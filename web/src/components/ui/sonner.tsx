import { HugeiconsIcon } from '@hugeicons/react';
import {
  Alert01Icon,
  CheckIcon,
  InformationCircleIcon,
} from '@hugeicons/core-free-icons';
import { Toaster as Sonner, type ToasterProps } from 'sonner';

/**
 * Sonner toaster themed with the Remotif palette. Kept in `ui/` so screens and
 * the store only ever call the shadcn toast surface (`sonner`'s `toast`).
 */
function Toaster(props: ToasterProps) {
  return (
    <Sonner
      position="top-center"
      offset={{ top: 62, left: 12, right: 12 }}
      mobileOffset={{ top: 62, left: 12, right: 12 }}
      visibleToasts={3}
      closeButton
      toastOptions={{
        duration: 3600,
        classNames: { toast: 'remotif-toast' },
        style: {
          background: 'var(--surface)',
          color: 'var(--ink)',
          border: '1px solid var(--line)',
          borderRadius: '15px',
          boxShadow: 'var(--shadow)',
        },
      }}
      icons={{
        success: <HugeiconsIcon icon={CheckIcon} size={17} strokeWidth={2.2} />,
        error: <HugeiconsIcon icon={Alert01Icon} size={17} strokeWidth={2} />,
        info: <HugeiconsIcon icon={InformationCircleIcon} size={17} strokeWidth={2} />,
      }}
      {...props}
    />
  );
}

export { Toaster };
