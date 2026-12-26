import { onTermExit, onTermOutput, termClose, termCreate, termResize, termWrite } from "../core";

export interface TerminalSessionSnapshot {
  id: string;
  buffer: string;
  exited: boolean;
}

interface TerminalSession extends TerminalSessionSnapshot {
  key: string;
  cwd: string;
  shell?: string;
  subscribers: Set<(data: string) => void>;
  exitSubscribers: Set<() => void>;
}

const MAX_BUFFER = 400_000;
const sessions = new Map<string, TerminalSession>();
const starting = new Map<string, Promise<TerminalSession>>();
let listenersReady: Promise<void> | null = null;

function appendBuffer(session: TerminalSession, data: string): void {
  session.buffer += data;
  if (session.buffer.length > MAX_BUFFER) session.buffer = session.buffer.slice(-MAX_BUFFER);
}

function ensureListeners(): Promise<void> {
  if (!listenersReady) {
    listenersReady = (async () => {
      await onTermOutput((id, data) => {
        for (const session of sessions.values()) {
          if (session.id !== id) continue;
          appendBuffer(session, data);
          for (const subscriber of session.subscribers) subscriber(data);
        }
      });
      await onTermExit((id) => {
        for (const session of sessions.values()) {
          if (session.id !== id || session.exited) continue;
          session.exited = true;
          appendBuffer(session, "\r\n[process exited]\r\n");
          for (const subscriber of session.exitSubscribers) subscriber();
        }
      });
    })();
  }
  return listenersReady;
}

async function createSession(key: string, cwd: string, shell: string | undefined, cols: number, rows: number): Promise<TerminalSession> {
  const id = await termCreate(cwd, cols, rows, shell);
  const session: TerminalSession = {
    key, id, buffer: "", exited: false, cwd, shell,
    subscribers: new Set(), exitSubscribers: new Set(),
  };
  sessions.set(key, session);
  return session;
}

export async function acquireTerminalSession(
  key: string, cwd: string, shell: string | undefined, cols: number, rows: number,
): Promise<TerminalSessionSnapshot> {
  await ensureListeners();
  const current = sessions.get(key);
  if (current && current.cwd === cwd && current.shell === shell) {
    await termResize(current.id, cols, rows).catch(() => undefined);
    return { id: current.id, buffer: current.buffer, exited: current.exited };
  }
  if (current) {
    sessions.delete(key);
    await termClose(current.id).catch(() => undefined);
  }
  const pending = starting.get(key);
  if (pending) {
    const session = await pending;
    return { id: session.id, buffer: session.buffer, exited: session.exited };
  }
  const promise = createSession(key, cwd, shell, cols, rows).finally(() => starting.delete(key));
  starting.set(key, promise);
  const session = await promise;
  return { id: session.id, buffer: session.buffer, exited: session.exited };
}

export function subscribeTerminalSession(
  key: string,
  onData: (data: string) => void,
  onExit: () => void,
): () => void {
  const session = sessions.get(key);
  if (!session) return () => undefined;
  session.subscribers.add(onData);
  session.exitSubscribers.add(onExit);
  return () => {
    session.subscribers.delete(onData);
    session.exitSubscribers.delete(onExit);
  };
}

export function writeTerminalSession(key: string, data: string): void {
  const session = sessions.get(key);
  if (session && !session.exited) void termWrite(session.id, data).catch(() => undefined);
}

export function resizeTerminalSession(key: string, cols: number, rows: number): void {
  const session = sessions.get(key);
  if (session && !session.exited) void termResize(session.id, cols, rows).catch(() => undefined);
}

export async function restartTerminalSession(key: string): Promise<void> {
  const session = sessions.get(key);
  if (!session) return;
  sessions.delete(key);
  await termClose(session.id).catch(() => undefined);
}

export async function closeTerminalSession(key: string): Promise<void> {
  const session = sessions.get(key);
  sessions.delete(key);
  if (session) await termClose(session.id).catch(() => undefined);
}