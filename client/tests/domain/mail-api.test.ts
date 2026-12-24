// How long the composer waits for the service (docs/mail.md, 「Writing」): a call that never ends would keep the form
// closed to writing for good.

import { afterEach, expect, jest, test } from "bun:test";
import { createFetch } from "ofetch";

import { mailApi } from "../../app/domain/mail-api";

// What the app hands the relay's addresses: no base path and no relay base of a host's.
Object.assign(globalThis, { useAppConfig: () => ({ bmoUi: {} }), useRuntimeConfig: () => ({ app: { baseURL: "/" } }) });

const PASSED_MS = 61_000;
const relayed = globalThis.$fetch;
// The clock's own, which stays real while a test turns the hands of the others.
const soon = globalThis.setImmediate;

afterEach(() => {
  jest.useRealTimers();
  globalThis.$fetch = relayed;
});

test("a call of a draft whose answer stops after its headers fails once its time has passed", async () => {
  const server = Bun.serve({
    port: 0,
    fetch: () => new Response(new ReadableStream({ start: (body) => body.enqueue(new TextEncoder().encode('{"id":')) }), { headers: { "content-type": "application/json" } }),
  });
  const api = mailApi("box");
  const calls: Record<string, () => Promise<unknown>> = {
    start: () => api.startDraft("new"),
    read: () => api.openDraft("d1"),
    save: () => api.saveDraft("d1", "r1", { body: "<p>An answer</p>" }),
    discard: () => api.discardDraft("d1"),
    send: () => api.send("d1", "r1", []),
  };

  try {
    for (const [name, call] of Object.entries(calls)) {
      const headed = Promise.withResolvers<void>();

      globalThis.$fetch = createFetch({
        fetch: (async (path: string, options: RequestInit) => {
          const response = await fetch(new URL(path, server.url), options);

          soon(headed.resolve);

          return response;
        }) as typeof fetch,
      }) as typeof $fetch;
      jest.useFakeTimers();

      const ended = call().then(() => "answered", () => "failed");

      await headed.promise;
      jest.advanceTimersByTime(PASSED_MS);
      jest.useRealTimers();
      expect(`${name} ${await Promise.race([ended, Bun.sleep(1_000).then(() => "waits on")])}`).toBe(`${name} failed`);
    }
  } finally {
    await server.stop(true);
  }
});
