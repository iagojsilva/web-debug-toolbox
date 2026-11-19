import { Injectable } from '@angular/core';
import { Channel, invoke } from '@tauri-apps/api/core';
import { toAppError } from './app-error';

export type { AppError, AppErrorKind } from './app-error';
export { toAppError } from './app-error';

/**
 * Thin, mockable wrapper around the Tauri IPC API.
 * Every backend call goes through here so tests can replace it with `{ provide: TauriService, useValue: mock }`.
 */
@Injectable({ providedIn: 'root' })
export class TauriService {
  /** Calls a Rust command. Rejects with a normalized `AppError`. */
  async invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
    try {
      return await invoke<T>(cmd, args);
    } catch (e) {
      throw toAppError(e);
    }
  }

  /** Creates an IPC channel whose messages are delivered to `onMessage`. */
  createChannel<T>(onMessage: (message: T) => void): Channel<T> {
    const channel = new Channel<T>();
    channel.onmessage = onMessage;
    return channel;
  }
}
