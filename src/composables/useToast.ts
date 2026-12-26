import { ref } from "vue";

export type ToastKind = "success" | "error" | "info" | "warning";

export interface ToastItem {
  id: number;
  kind: ToastKind;
  message: string;
}

const toasts = ref<ToastItem[]>([]);
let nextToastId = 1;

function push(kind: ToastKind, message: string) {
  const id = nextToastId++;
  toasts.value.push({ id, kind, message });
  window.setTimeout(() => {
    dismiss(id);
  }, 3400);
}

function dismiss(id: number) {
  toasts.value = toasts.value.filter((t) => t.id !== id);
}

export const toast = {
  items: toasts,
  dismiss,
  success: (msg: string) => push("success", msg),
  error: (msg: string) => push("error", msg),
  info: (msg: string) => push("info", msg),
  warning: (msg: string) => push("warning", msg),
};
