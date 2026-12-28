import { useEffect, useId, useRef, useSyncExternalStore } from "react";
import { Button, Modal } from "./ui";
import { t } from "../i18n";

type ConfirmRequest = {
  id: number;
  message: string;
  okLabel: string;
  resolve: (ok: boolean) => void;
};

const queue: ConfirmRequest[] = [];
const listeners = new Set<() => void>();
let nextId = 0;

function notify() {
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function getSnapshot(): ConfirmRequest | null {
  return queue[0] ?? null;
}

function settle(id: number, ok: boolean) {
  const head = queue[0];
  if (!head || head.id !== id) return;
  queue.shift();
  notify();
  head.resolve(ok);
}

export function confirmDialog(message: string, okLabel?: string): Promise<boolean> {
  return new Promise((resolve) => {
    queue.push({ id: ++nextId, message, okLabel: okLabel ?? t("common.action.yes"), resolve });
    notify();
  });
}

export function ConfirmDialog({
  message,
  okLabel,
  onConfirm,
  onCancel,
}: {
  message: string;
  okLabel: string;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const messageId = useId();
  const cancelRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    cancelRef.current?.focus();
    return () => previous?.focus();
  }, []);

  return (
    <Modal
      title="S2MM"
      role="alertdialog"
      describedBy={messageId}
      onClose={onCancel}
      width="max-w-md"
      footer={
        <>
          <Button variant="ghost" ref={cancelRef} onClick={onCancel}>
            {t("common.action.cancel")}
          </Button>
          <Button variant="danger" onClick={onConfirm}>
            {okLabel}
          </Button>
        </>
      }
    >
      <p id={messageId} className="whitespace-pre-line text-sm leading-relaxed text-text">
        {message}
      </p>
    </Modal>
  );
}

export function ConfirmHost(): JSX.Element | null {
  const request = useSyncExternalStore(subscribe, getSnapshot, getSnapshot);
  if (!request) return null;
  return (
    <ConfirmDialog
      key={request.id}
      message={request.message}
      okLabel={request.okLabel}
      onConfirm={() => settle(request.id, true)}
      onCancel={() => settle(request.id, false)}
    />
  );
}
