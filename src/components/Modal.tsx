import { useEffect, useRef, type ReactNode } from "react";
import { X } from "lucide-react";

interface ModalProps {
  open: boolean;
  onClose: () => void;
  title: string;
  maxWidthClass?: string;
  children: ReactNode;
}

export function Modal({ open, onClose, title, maxWidthClass = "max-w-lg", children }: ModalProps) {
  const boxRef = useRef<HTMLDivElement>(null);
  const dirtyRef = useRef(false);

  const attemptClose = () => {
    if (dirtyRef.current) {
      const ok = window.confirm("Discard unsaved changes in this form?");
      if (!ok) return;
    }
    dirtyRef.current = false;
    onClose();
  };

  useEffect(() => {
    if (!open) {
      dirtyRef.current = false;
      return;
    }

    // Focus primary input inside modal automatically for fast keyboard entry
    const focusTimer = window.setTimeout(() => {
      const el = boxRef.current;
      if (!el) return;
      const target =
        el.querySelector<HTMLElement>("[data-autofocus='true']") ||
        el.querySelector<HTMLElement>(
          "input:not([type='hidden']):not([disabled]), select:not([disabled]), textarea:not([disabled])"
        );
      target?.focus();
    }, 20);

    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        attemptClose();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.clearTimeout(focusTimer);
      window.removeEventListener("keydown", onKey);
    };
  }, [open, onClose]);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 backdrop-blur-sm p-4"
      role="dialog"
      aria-modal="true"
      aria-label={title}
    >
      <div
        ref={boxRef}
        onInput={() => {
          dirtyRef.current = true;
        }}
        onSubmit={() => {
          dirtyRef.current = false;
        }}
        className={`w-full ${maxWidthClass} bg-surface border border-border rounded-2xl shadow-2xl overflow-hidden max-h-[90vh] flex flex-col`}
      >
        <div className="flex items-center justify-between px-5 py-4 border-b border-border">
          <h2 className="text-lg font-semibold text-foreground">{title}</h2>
          <button
            type="button"
            onClick={attemptClose}
            aria-label="Close modal"
            title="Close (Esc)"
            className="p-1.5 rounded-lg text-muted hover:text-foreground hover:bg-surface-hover"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
        <div className="p-5 overflow-y-auto custom-scrollbar">{children}</div>
      </div>
    </div>
  );
}
