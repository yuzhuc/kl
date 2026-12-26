export function focusComposer(): void {
  globalThis.setTimeout(() => {
    document.querySelector<HTMLTextAreaElement>(".composer textarea")?.focus();
  }, 0);
}
