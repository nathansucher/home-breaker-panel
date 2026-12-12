import {
  MouseEvent as ReactMouseEvent,
  PointerEvent as ReactPointerEvent,
  ReactNode,
  useEffect,
  useRef,
} from 'react';

interface UseDialogBehaviorOptions {
  onClose: () => void;
  preventClose?: boolean;
}

/**
 * Shared accessible dialog behavior: Escape handling (respecting defaultPrevented and preventClose),
 * backdrop click dismissal without closing on drag-out text selection, and focus restoration.
 */
export function useDialogBehavior({
  onClose,
  preventClose = false,
}: UseDialogBehaviorOptions) {
  const dialogRef = useRef<HTMLDivElement | null>(null);
  const onCloseRef = useRef(onClose);
  const preventCloseRef = useRef(preventClose);
  const pointerDownTargetRef = useRef<EventTarget | null>(null);

  onCloseRef.current = onClose;
  preventCloseRef.current = preventClose;

  useEffect(() => {
    const previousFocus =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const dialogEl = dialogRef.current;

    if (dialogEl && !dialogEl.contains(document.activeElement)) {
      dialogEl.focus({ preventScroll: true });
    }

    return () => {
      if (previousFocus && previousFocus.isConnected) {
        previousFocus.focus({ preventScroll: true });
      }
    };
  }, []);

  useEffect(() => {
    function handleKeyDown(e: KeyboardEvent) {
      if (e.key !== 'Escape' || e.defaultPrevented) return;
      if (preventCloseRef.current) return;
      e.preventDefault();
      onCloseRef.current();
    }

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, []);

  function handleBackdropPointerDown(e: ReactPointerEvent<HTMLDivElement>) {
    pointerDownTargetRef.current = e.target;
  }

  function handleBackdropClick(e: ReactMouseEvent<HTMLDivElement>) {
    const downTarget = pointerDownTargetRef.current;
    pointerDownTargetRef.current = null;
    if (preventCloseRef.current) return;
    if (
      e.target === e.currentTarget &&
      (downTarget === null || downTarget === e.currentTarget)
    ) {
      onCloseRef.current();
    }
  }

  return {
    dialogRef,
    handleBackdropPointerDown,
    handleBackdropClick,
  };
}

interface ModalProps {
  titleId: string;
  descriptionId?: string;
  onClose: () => void;
  preventClose?: boolean;
  maxWidthClass?: string;
  panelClassName?: string;
  backdropClassName?: string;
  children: ReactNode;
}

export function Modal({
  titleId,
  descriptionId,
  onClose,
  preventClose = false,
  maxWidthClass = 'max-w-lg',
  panelClassName = '',
  backdropClassName = 'items-center bg-black/75 p-4',
  children,
}: ModalProps) {
  const { dialogRef, handleBackdropPointerDown, handleBackdropClick } =
    useDialogBehavior({ onClose, preventClose });

  return (
    <div
      className={`fixed inset-0 z-50 flex justify-center backdrop-blur-xs ${backdropClassName}`}
      onPointerDown={handleBackdropPointerDown}
      onClick={handleBackdropClick}
    >
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        aria-describedby={descriptionId}
        tabIndex={-1}
        className={`max-h-[90vh] w-full ${maxWidthClass} overflow-y-auto rounded-2xl border border-slate-200 bg-white p-6 shadow-2xl outline-none dark:border-slate-800 dark:bg-slate-900 ${panelClassName}`}
      >
        {children}
      </div>
    </div>
  );
}
