// What the app gives every module of the screen without an import, as far as the modules tested here use it. `var`
// puts the fetcher on `globalThis`, where a test hands in its own.
declare var $fetch: typeof import("ofetch").$fetch;
declare function useAppConfig(): { bmoUi: { relayBase?: string; locale: string } };
declare function useRuntimeConfig(): { app: { baseURL: string } };
