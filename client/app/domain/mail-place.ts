import { mailPath, parseMailPath } from "./mail";

import type { MailAccount } from "../../shared/mail";
import type { Ref } from "vue";

// The mail screen's place, which is its address (docs/mail.md, 「The screen」): the account, the view, the
// conversation, the search, the page and the unread filter, and the ways of moving between them.
export function useMailPlace(accounts: Ref<MailAccount[] | null>, nextBefore: Ref<number | null>) {
  const route = useRoute();
  const router = useRouter();

  const segments = computed(() => {
    const path = route.params.path;

    return Array.isArray(path) ? path : typeof path === "string" && path !== "" ? [path] : [];
  });
  const place = computed(() => parseMailPath(segments.value, accounts.value?.[0]?.name ?? null));
  const query = computed(() => (typeof route.query.q === "string" ? route.query.q : ""));
  // The page of the view the address names, from 1, and the message time it is read from.
  const pageNumber = computed(() => {
    const value = Number(route.query.page ?? 1);

    return Number.isSafeInteger(value) && value > 1 ? value : 1;
  });
  const before = computed(() => {
    const value = Number(route.query.before);

    return pageNumber.value > 1 && Number.isSafeInteger(value) ? value : null;
  });
  // Whether the list holds back what has been read: in the address, so a link opens the list as it was read.
  const unreadOnly = computed(() => route.query.unread === "1");

  // The cursor each page of this visit was read from, by its number, so stepping back a page asks the
  // same messages again. A page opened from a link has no pages before it known, and steps back to the first.
  const cursors = new Map<number, number>();

  function keepCursor(): void {
    if (before.value !== null) cursors.set(pageNumber.value, before.value);
  }

  function forgetCursors(): void {
    cursors.clear();
  }

  function go(change: Partial<{ view: string; thread: string | null }>, extra: Record<string, string> = {}): void {
    if (place.value === null) return;

    const next = { ...place.value, ...change };
    const target = mailPath(next);
    // An empty value in `extra` says to drop that word rather than to write it empty, which is how a
    // list is put back to its first page or to holding what was read.
    const params = new URLSearchParams(Object.entries(extra).filter(([, value]) => value !== ""));

    if (next.view === "search" && query.value !== "" && extra.q === undefined) params.set("q", query.value);

    if (pageNumber.value > 1 && change.view === undefined && extra.page === undefined) {
      params.set("page", String(pageNumber.value));

      if (before.value !== null) params.set("before", String(before.value));
    }

    // The unread filter goes wherever the screen goes, folder and thread alike: it is a way of reading
    // rather than a place, and one chosen in the inbox holds in the next folder opened.
    if (unreadOnly.value && extra.unread === undefined) params.set("unread", "1");

    const search = params.toString();

    void router.push(search === "" ? target : `${target}?${search}`);
  }

  function backToList(): void {
    if (window.history.state?.back !== undefined && window.history.state.back !== null) {
      router.back();
    } else {
      go({ thread: null });
    }
  }

  // A page forward is asked from the last message's time; a page back from the cursor that page was read
  // from this visit, else from the first page.
  function goToPage(step: 1 | -1): void {
    const target = pageNumber.value + step;
    const words: Record<string, string> = query.value !== "" ? { q: query.value } : {};
    const cursor = target <= 1 ? null : step === 1 ? nextBefore.value : (cursors.get(target) ?? null);

    if (cursor === null) {
      go({ thread: null }, { ...words, page: "", before: "" });

      return;
    }

    go({ thread: null }, { ...words, page: String(target), before: String(cursor) });
  }

  function search(text: string): void {
    if (text === "") {
      go({ view: "inbox", thread: null });
    } else {
      go({ view: "search", thread: null }, { q: text });
    }
  }

  function onlyUnread(on: boolean): void {
    go({}, { unread: on ? "1" : "", page: "", before: "" });
  }

  return { segments, place, query, pageNumber, before, unreadOnly, keepCursor, forgetCursors, go, backToList, goToPage, search, onlyUnread };
}
