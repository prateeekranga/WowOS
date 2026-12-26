import { mockIconUrl } from '../mock/icons';
import { shell } from '../state.svelte';
import type { SurfaceName } from '../types';
import type { Bridge } from './index';
import { mockPaintUrl } from './mock-paint';

// Wire format shared with the mock core (`lib/mock/core.ts`). The mock core lives in the stage
// page; surfaces shown in its frames reach it over a BroadcastChannel, which mirrors the real
// arrangement of one core serving several windows.

export const MOCK_CHANNEL = 'wowos-mock';

export type MockMessage =
  | { t: 'invoke'; id: number; from: SurfaceName; command: string; args: Record<string, unknown> }
  | { t: 'result'; id: number; to: SurfaceName; ok: boolean; value: unknown }
  | { t: 'event'; to: SurfaceName | '*'; event: string; payload: unknown }
  | { t: 'ping'; from: SurfaceName }
  | { t: 'pong' };

function waitForCore(channel: BroadcastChannel, surface: SurfaceName, ms: number): Promise<boolean> {
  return new Promise((resolve) => {
    const done = (found: boolean) => {
      channel.removeEventListener('message', onMessage);
      clearTimeout(timer);
      resolve(found);
    };
    const onMessage = (e: MessageEvent<MockMessage>) => {
      if (e.data.t === 'pong') done(true);
    };
    const timer = setTimeout(() => done(false), ms);
    channel.addEventListener('message', onMessage);
    channel.postMessage({ t: 'ping', from: surface } satisfies MockMessage);
  });
}

export async function createMockBridge(surface: SurfaceName): Promise<Bridge> {
  const channel = new BroadcastChannel(MOCK_CHANNEL);

  // A surface opened on its own (not inside the stage) has no core to talk to, so it starts one.
  if (surface !== 'stage' && !(await waitForCore(channel, surface, 250))) {
    const { startMockCore } = await import('../mock/core');
    startMockCore();
  }

  let nextId = 1;
  const pending = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error) => void }>();
  const handlers = new Map<string, Set<(payload: unknown) => void>>();

  channel.addEventListener('message', (e: MessageEvent<MockMessage>) => {
    const m = e.data;
    if (m.t === 'result' && m.to === surface) {
      const p = pending.get(m.id);
      if (!p) return;
      pending.delete(m.id);
      if (m.ok) p.resolve(m.value);
      else p.reject(new Error(String(m.value)));
    } else if (m.t === 'event' && (m.to === '*' || m.to === surface)) {
      handlers.get(m.event)?.forEach((h) => h(m.payload));
    }
  });

  return {
    mock: true,
    surface,
    invoke<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
      const id = nextId++;
      return new Promise<T>((resolve, reject) => {
        pending.set(id, { resolve: resolve as (v: unknown) => void, reject });
        channel.postMessage({ t: 'invoke', id, from: surface, command, args } satisfies MockMessage);
      });
    },
    async listen<T>(event: string, handler: (payload: T) => void): Promise<() => void> {
      let set = handlers.get(event);
      if (!set) handlers.set(event, (set = new Set()));
      const h = handler as (payload: unknown) => void;
      set.add(h);
      return () => set.delete(h);
    },
    iconUrl(key: string, size: number): string {
      return mockIconUrl(key, size, shell.s?.settings.appearance.appIcons);
    },
    paintUrl: mockPaintUrl,
  };
}
