import { SequenceGuard } from "../lib/coreEvents";
import type { UiState } from "../lib/uiState";
import { toUiState } from "./persistence";
import { stateWrite } from "../core";
import { useAppStore } from "./appStore";

export const sessionRef = { current: null as string | null };
export const turnIdRef = { current: null as string | null };
export const seqGuard = new SequenceGuard();
export const rawStateRef = { current: {} as UiState };
let stateImported = false;
export function markStateImported(): void { stateImported = true; }

export function setActiveSessionId(sessionId: string | null): void {
  sessionRef.current = sessionId;
  useAppStore.setState({ activeSession: sessionId });
}

export function setTurnId(turnId: string | null): void {
  turnIdRef.current = turnId;
}

export function rememberRawState(raw: UiState | null | undefined): void {
  rawStateRef.current = raw ?? {};
}

export async function saveCurrentState(): Promise<void> {
  if (stateImported) return;
  const state = useAppStore.getState();
  const next = toUiState(state, rawStateRef.current);
  rawStateRef.current = next;
  await stateWrite(next);
}