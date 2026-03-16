import { useEffect, useId } from 'react';

interface DialogA11yOptions {
  open: boolean;
  onClose: () => void;
}

export function useDialogA11y({ open, onClose }: DialogA11yOptions) {
  const titleId = useId();

  useEffect(() => {
    if (!open) return;

    const previousActive = document.activeElement instanceof HTMLElement ? document.activeElement : null;

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        onClose();
      }
    };

    document.addEventListener('keydown', handleKeyDown);

    return () => {
      document.removeEventListener('keydown', handleKeyDown);
      previousActive?.focus();
    };
  }, [open, onClose]);

  return { titleId };
}
