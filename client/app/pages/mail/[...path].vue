<template>
  <!-- The mail screen (docs/mail.md, 「The screen」). Where there is room the mail nav, the list and
       the thread stand side by side behind splitters, each scrolling on its own; on a phone the list
       is the body, a thread stands over it, and the mail nav rises from the bottom edge. The
       place — account, view, conversation and search — is the address. -->
  <UDashboardPanel id="mail" :ui="{ body: 'p-0 sm:p-0 gap-0 sm:gap-0 overflow-y-hidden [&>*]:max-w-none' }">
    <!-- Under a console that offers its title bar the console draws it; alone, the screen draws its own. -->
    <template v-if="!barOffered" #header>
      <UDashboardNavbar :title="$t('mail.title.screen')" icon="i-material-symbols-mail-outline" />
    </template>

    <template #body>
      <!-- With no account there is nothing to compose from, so the screen's one create button adds
           an account instead (docs/mail.md, 「The screen」): at the right end of a row of its own on a
           wide screen, floating on a phone, where no row is drawn for it; under it a one-line empty state. -->
      <div v-if="accounts !== null && accounts.length === 0" class="flex min-h-0 flex-1 flex-col">
        <ToolBar v-if="!narrow" :label="$t('mail.aria.accounts')">
          <CreateButton class="ms-auto" :label="$t('mail.action.account_add')" :shortcut="CREATE_KEY" @click="accountsOpen = true" />
        </ToolBar>
        <CreateButton v-else :label="$t('mail.action.account_add')" :shortcut="CREATE_KEY" @click="accountsOpen = true" />
        <p class="p-6 text-center text-sm text-muted">{{ $t("mail.status.no_accounts") }}</p>
      </div>

      <!-- The screen's frame stands while the accounts are read, the list keeping its own place
           inside it: what waits for the accounts is the nav's rows and the list's rows, and each
           of them turns into its content once, where it stands. Which frame it is — the splitter or
           the phone's list — is the browser's to say, so the server draws the body empty rather
           than a frame the phone would then trade for its own. -->
      <template v-else-if="painted && (accounts === null || place !== null)">
        <div v-if="narrow" class="relative flex min-h-0 flex-1 flex-col">
          <!-- The list is the body and never leaves it: a thread stands over the list rather than
               in its place, so the list is not taken down and put up again and its scroll, its
               selection and the page it had read are where they were when the thread closes. The
               thread is still a step of its own in the address, so back closes it and a link opens
               it; while it stands the list under it is out of reach. -->
          <MailList
            ref="list"
            v-bind="listProps"
            :narrow="true"
            :choosing="choosing"
            :marking-read="markingRead"
            :inert="place !== null && place.thread !== null"
            @open="openConversation"
            @toggle="toggle"
            @hold="hold"
            @choose="selected = $event"
            @star="starOne"
            @select="selectKind"
            @act="act"
            @move="moveTo"
            @label="labelSelected"
            @refresh="refresh"
            @read-all="readAll"
            @page="goToPage"
            @search="search"
            @unread-only="onlyUnread"
            @nav="navDrawer = true"
            @stop-choosing="stopChoosing"
          >
            <!-- It floats on a phone, so it stands only while the list is what is read: not under a
                 thread, and never while rows are being chosen, when the list's row holds no cell for it. -->
            <template #create="{ cellClass }">
              <CreateButton v-if="place?.thread == null" :class="cellClass" :label="$t('mail.action.compose')" :shortcut="CREATE_KEY" @click="compose" />
            </template>
          </MailList>

          <div v-if="place !== null && place.thread !== null" class="absolute inset-0 z-30 flex min-h-0 flex-col bg-default">
            <MailThread
              v-bind="threadProps"
              :narrow="true"
              @back="backToList"
              @write="write"
              @receipt="answerReceipt"
            />
          </div>

          <UDrawer v-model:open="navDrawer" :title="$t('mail.label.folders')" :ui="FULL_SHEET">
            <template #body>
              <MailNav
                v-if="navProps !== null"
                v-bind="navProps"
                :folded="false"
                :foldable="false"
                @accounts="navDrawer = false; accountsOpen = true"
                @settings="navDrawer = false; settingsOpen = true"
                @navigated="navDrawer = false"
              />
            </template>
          </UDrawer>
        </div>

        <USplitter
          v-else
          ref="sides"
          id="mail-splitter"
          auto-save-id="bmo-mail-splitter"
          :items="SIDES"
          :ui="{ handle: SPLIT_HANDLE }"
          class="min-h-0 flex-1"
          @collapse="onFold($event, true)"
          @expand="onFold($event, false)"
        >
          <template #nav>
            <div class="flex min-h-0 min-w-0 flex-1 flex-col">
              <ContentSkeleton v-if="navProps === null" class="p-3" :rows="8" listClass="flex flex-col" :label="$t('mail.status.accounts_loading')">
                <div class="flex h-8 items-center gap-2 px-2">
                  <SkeletonBar class="size-5 shrink-0 rounded-sm" />
                  <SkeletonBar class="h-4 w-32" />
                </div>
              </ContentSkeleton>
              <MailNav
                v-else
                v-bind="navProps"
                :folded="navFolded"
                :foldable="true"
                :drop-views="dropViews"
                @dropped="droppedOn"
                @accounts="accountsOpen = true"
                @settings="settingsOpen = true"
                @fold="foldNav"
              />
            </div>
          </template>

          <template #list>
            <div class="flex min-h-0 min-w-0 flex-1 flex-col">
              <MailList
                ref="list"
                v-bind="listProps"
                :narrow="false"
                :choosing="false"
                :marking-read="markingRead"
                @open="openConversation"
                @toggle="toggle"
                @hold="toggle"
                @choose="selected = $event"
                @star="starOne"
                @select="selectKind"
                @act="act"
                @move="moveTo"
                @label="labelSelected"
                @refresh="refresh"
                @read-all="readAll"
                @page="goToPage"
                @search="search"
                @unread-only="onlyUnread"
              >
                <template #create="{ cellClass }">
                  <CreateButton :class="cellClass" :label="$t('mail.action.compose')" :shortcut="CREATE_KEY" @click="compose" />
                </template>
              </MailList>
            </div>
          </template>

          <template #thread>
            <div class="flex min-h-0 min-w-0 flex-1 flex-col">
              <MailThread
                v-bind="threadProps"
                :narrow="false"
                @back="backToList"
                @write="write"
                @receipt="answerReceipt"
              />
            </div>
          </template>
        </USplitter>

        <MailComposer ref="composer" :accounts="accounts ?? []" :narrow="narrow" @sent="onSent" @saved="onDraftSaved" />

        <MailSheet v-model:open="settingsOpen" :narrow="narrow" :title="$t('mail.action.settings')" :description="address" width="sm:max-w-3xl" :dirty="settingsDirty">
          <MailSettingsBody v-model:dirty="settingsDirty" :api="api" :labels="labels" :folders="folders" :moves="movesMail" @labels="refreshAll" @settings="loadSettings" />
        </MailSheet>

        <UModal v-if="movesMail" v-model:open="spamAsk" :title="$t('mail.action.report_spam')" :ui="{ footer: 'justify-end' }">
          <template #body>
            <UCheckbox v-model="spamSenders" :label="$t('mail.label.register_spam_senders', { n: countText(spamAddresses.length) })" :disabled="spamAddresses.length === 0" />
          </template>
          <template #footer>
            <UButton color="neutral" variant="ghost" :label="$t('common.action.cancel')" @click="spamAsk = false" />
            <UButton :label="$t('mail.action.report_spam')" :loading="acting" @click="confirmSpam" />
          </template>
        </UModal>
      </template>

      <!-- One's own accounts stand apart from the frame, so the empty state of a screen with no
           account opens them as well as the nav. -->
      <MailSheet v-model:open="accountsOpen" :narrow="narrow" :title="$t('mail.title.accounts')" width="sm:max-w-2xl" :dirty="accountsDirty">
        <MailAccounts v-model:dirty="accountsDirty" :accounts="accounts ?? []" @added="onAccountAdded" @removed="onAccountRemoved" />
      </MailSheet>
    </template>
  </UDashboardPanel>
</template>

<script setup lang="ts">
import { inject } from "vue";

import { mailFailure } from "../../domain/mail-refusals";
import { useIsland } from "bmo-ui/app/domain/island";
import { usePainted } from "bmo-ui/app/domain/loading";
import { accountMoves, CREATE_KEY, mailPath, PAGE_MESSAGES, shortcutOf, viewFolder, viewRole, viewTitle } from "../../domain/mail";
import { useMailActions } from "../../domain/mail-actions";
import { mailAccountKinds, mailAccounts, mailApi, pageQuery } from "../../domain/mail-api";
import { finishAuthorization } from "../../domain/mail-authorization";
import { loadMailEditor } from "../../domain/mail-editor-load";
import { useMailPlace } from "../../domain/mail-place";
import { useMailSending } from "../../domain/mail-sending";
import { useMailStream } from "../../domain/mail-stream";
import { useMailSummary } from "../../domain/mail-summary";
import { countText } from "bmo-ui/app/domain/numbers";
import { useNarrow } from "bmo-ui/app/domain/screen";
import { FULL_SHEET, SPLIT_HANDLE } from "bmo-ui/app/domain/side-parts";

import { conversationsOf, isRead, SEEN } from "../../../shared/mail";

import type { MailAccount, MailAccountKind, MailConversation, MailEvent, MailFolder, MailLabel, MailMessage, MailSettings } from "../../../shared/mail";
import type { SplitterItem } from "@nuxt/ui";

// The mail screen is one screen for every place inside it: the account, the folder, the search and
// the conversation are all the same three regions reading a different place, and the screen reads
// the address itself and answers it. Named by its own address it would be a different screen for
// every conversation — torn down and built again on each one — and the list a conversation stands
// over would be gone with it.
definePageMeta({ key: () => "mail" });

const SIDES: SplitterItem[] = [
  { slot: "nav", minSize: 12, defaultSize: 16, collapsible: true, collapsedSize: 4 },
  { slot: "list", minSize: 25, defaultSize: 40 },
  { slot: "thread", minSize: 25, defaultSize: 44 },
];

// How long a burst of changes the stream tells of is gathered before the list is read again.
const GATHER_MS = 400;

const route = useRoute();
const router = useRouter();
const { t } = useI18n();
// Whether a console offers its title bar, under the key bmo-ui's bundle contract names.
const barOffered = inject("bmo-console-title-bar", null) !== null;
const island = useIsland(t);
const narrow = useNarrow();
const painted = usePainted();

const accounts = ref<MailAccount[] | null>(null);
// The kinds of account the service declares, which say what an account of each can do.
const kinds = ref<MailAccountKind[] | null>(null);
const folders = ref<MailFolder[]>([]);
const labels = ref<MailLabel[]>([]);
const conversations = ref<MailConversation[] | null>(null);
// Whether older messages stand past the page, and the cursor the next page is asked from.
const more = ref(false);
const nextBefore = ref<number | null>(null);
const listFailure = ref("");
const loading = ref(false);
const threadMessages = ref<MailMessage[] | null>(null);
const threadFailure = ref("");
const navDrawer = ref(false);
const navFolded = ref(false);
const accountsOpen = ref(false);
const accountsDirty = ref(false);
const settingsOpen = ref(false);
const settingsDirty = ref(false);
const settings = ref<MailSettings | null>(null);

const showImages = computed(() => settings.value?.showImages === true);

// What each conversation's messages were when they were last read. A conversation opened again is
// shown from here at once and read again behind it, so pressing a row that has been read before
// puts its messages up rather than a skeleton. It is this visit's own and is dropped with the page.
const threadsRead = new Map<string, MailMessage[]>();

const list = useTemplateRef<{ focusSearch: () => void }>("list");
const composer = useTemplateRef<{ start: (read: () => Promise<import("#shared/mail").Draft>) => Promise<boolean> }>("composer");
const sides = useTemplateRef<{ panelsRef: Array<{ collapse: () => void; expand: () => void }> }>("sides");

const { segments, place, query, pageNumber, before, unreadOnly, keepCursor, forgetCursors, go, backToList, goToPage, search, onlyUnread } = useMailPlace(accounts, nextBefore);
const address = computed(() => accounts.value?.find((one) => one.name === place.value?.account)?.address ?? "");
// Made again only for another account: a settings form reads itself again whenever this changes, and the
// address changes under an open sheet.
const openAccount = computed(() => place.value?.account ?? "");
const api = computed(() => mailApi(openAccount.value));
// Whether the open account's mailbox moves mail between folders: where it does not, nothing that moves
// mail is drawn or answered (docs/mail.md, 「The screen」).
const movesMail = computed(() => accountMoves(accounts.value?.find((one) => one.name === place.value?.account), kinds.value));
const role = computed(() => (place.value === null ? null : viewRole(place.value.view, folders.value)));
const title = computed(() => (place.value === null ? "" : viewTitle(t, place.value.view, labels.value, folders.value)));
// The one folder the view reads, which mark-all-read marks and whose count the range stands against.
const openFolder = computed(() => (place.value === null ? null : viewFolder(place.value.view, folders.value)));

const {
  selected,
  focused,
  choosing,
  spamAsk,
  spamSenders,
  spamAddresses,
  acting,
  markingRead,
  moveTargets,
  dropViews,
  resetSelection,
  keepListed,
  toggle,
  hold,
  stopChoosing,
  selectKind,
  act,
  confirmSpam,
  moveTo,
  droppedOn,
  labelSelected,
  starOne,
  readAll,
  answerReceipt,
} = useMailActions({
  api,
  conversations,
  folders,
  labels,
  openFolder,
  movesMail,
  address,
  thread: computed(() => place.value?.thread ?? null),
  narrow,
  closeThread: () => go({ thread: null }),
  refreshAll,
  reloadThread: loadThread,
});

const listProps = computed(() => ({
  conversations: conversations.value,
  total: unreadOnly.value ? null : (openFolder.value?.totalCount ?? null),
  offset: (pageNumber.value - 1) * PAGE_MESSAGES,
  page: pageNumber.value,
  more: more.value,
  labels: labels.value,
  moveTargets: moveTargets.value,
  moves: movesMail.value,
  view: place.value?.view ?? "inbox",
  title: title.value,
  role: role.value,
  address: address.value,
  query: query.value,
  unreadOnly: unreadOnly.value,
  readAll: openFolder.value !== null,
  selected: selected.value,
  focused: focused.value,
  loading: loading.value,
  failure: listFailure.value,
}));

const threadProps = computed(() => ({
  messages: place.value?.thread == null ? [] : threadMessages.value,
  labels: labels.value,
  account: place.value?.account ?? "",
  address: address.value,
  failure: threadFailure.value,
  showImages: showImages.value,
}));

// Every account's inbox at a glance, read on mount and whenever a folder's counts move.
const { summary, refresh: refreshSummary } = useMailSummary();

const unreadByAccount = computed<Record<string, boolean>>(() => Object.fromEntries((summary.value?.accounts ?? []).map((one) => [one.name, one.unreadCount > 0])));

// What the mail nav stands on, once the accounts are read.
const navProps = computed(() =>
  accounts.value === null || place.value === null
    ? null
    : { accounts: accounts.value, account: place.value.account, view: place.value.view, folders: folders.value, labels: labels.value, unread: unreadByAccount.value },
);

async function loadAccounts(): Promise<void> {
  try {
    accounts.value = await mailAccounts();
  } catch (error) {
    accounts.value = [];
    listFailure.value = mailFailure(t, error, t("mail.error.accounts_failed"));
  }
}

// The kinds the service declares, read once with the accounts.
async function loadKinds(): Promise<void> {
  try {
    kinds.value = await mailAccountKinds();
  } catch {
    // Kinds that could not be read leave every action standing, as on an account that moves mail.
  }
}

// The account's own settings, for what a message shows as it opens. They are read with the folders
// and again whenever the settings screen writes them.
async function loadSettings(): Promise<void> {
  if (place.value === null) return;

  try {
    settings.value = await api.value.settings();
  } catch {
    // A setting that could not be read leaves the message showing what it shows by default.
  }
}

async function loadFolders(): Promise<void> {
  if (place.value === null) return;

  try {
    const [read, held] = await Promise.all([api.value.folders(), api.value.labels()]);

    folders.value = read;
    labels.value = held;
  } catch (error) {
    listFailure.value = mailFailure(t, error, t("mail.error.folders_failed"));
  }
}

let listAsked = 0;

async function loadList(): Promise<void> {
  if (place.value === null) return;

  const asked = ++listAsked;

  loading.value = true;

  try {
    // A role's view is asked by its folder once the folders are known; the inbox needs none.
    const page = await api.value.page(pageQuery(place.value.view, query.value, unreadOnly.value, folders.value), before.value);

    if (asked !== listAsked) return;

    conversations.value = conversationsOf(page.items);
    more.value = page.more;
    nextBefore.value = page.items.length === 0 ? null : page.items[page.items.length - 1]!.at;
    listFailure.value = "";

    keepCursor();
    keepListed(conversations.value);
  } catch (error) {
    if (asked === listAsked) listFailure.value = mailFailure(t, error, t("mail.error.list_failed"));
  } finally {
    if (asked === listAsked) loading.value = false;
  }
}

function threadKey(place: { account: string; thread: string | null }): string {
  return `${place.account}\u0000${place.thread ?? ""}`;
}

async function loadThread(): Promise<void> {
  const open = place.value;

  threadFailure.value = "";

  if (open === null || open.thread === null) {
    threadMessages.value = null;

    return;
  }

  // A conversation already read stands straight away and is read again underneath; only one never
  // read here puts up the skeleton.
  threadMessages.value = threadsRead.get(threadKey(open)) ?? null;

  try {
    const from = conversations.value?.find((one) => one.key === open.thread)?.messages[0]?.folderName ?? openFolder.value?.name ?? null;
    const { messages } = await api.value.thread(open.thread, from);

    if (place.value?.thread !== open.thread) return;

    threadMessages.value = messages;
    threadsRead.set(threadKey(open), messages);

    // Opening a thread reads it.
    const unread = messages.filter((one) => !isRead(one));

    if (unread.length > 0) {
      await api.value.markRead(unread, true);

      for (const one of messages) {
        if (!isRead(one)) one.flags = [...one.flags, SEEN];
      }

      const hit = conversations.value?.find((one) => one.key === open.thread);

      if (hit !== undefined) {
        hit.unread = false;
        hit.messages = hit.messages.map((one) => (isRead(one) ? one : { ...one, flags: [...one.flags, SEEN] }));
      }

      void loadFolders();
    }
  } catch (error) {
    threadFailure.value = mailFailure(t, error, t("mail.error.message_failed"));
  }
}

function refresh(): Promise<void> {
  return loadList();
}

async function refreshAll(): Promise<void> {
  await Promise.all([loadFolders(), loadList()]);
}

// What the stream tells of the account open here reads the list and the folders again, a burst of changes
// once; a folder's counts moving reads the summary the nav's marks stand on.
let gathering: ReturnType<typeof setTimeout> | null = null;

function onEvent(event: MailEvent): void {
  const account = (event.data as { accountName?: unknown }).accountName;

  if (event.kind === "folder.changed") void refreshSummary();

  if (event.kind.startsWith("account.")) {
    void loadAccounts();
    void refreshSummary();
    return;
  }

  if (account !== place.value?.account || event.kind === "send.changed") return;

  if (gathering !== null) clearTimeout(gathering);

  gathering = setTimeout(() => {
    gathering = null;
    void refreshAll();
  }, GATHER_MS);
}

useMailStream(onEvent, () => {
  void refreshSummary();
  void refreshAll();
});

// The editor is loaded apart from this screen, and fetched once the screen stands and the browser
// is idle, so the first composer opened finds it already here rather than on its skeleton.
onNuxtReady(() => {
  void loadMailEditor().catch(() => undefined);
});

// An account added opens; one removed leaves the screen on the first account that stands.
async function onAccountAdded(name: string): Promise<void> {
  accountsOpen.value = false;
  await loadAccounts();
  void refreshSummary();
  await router.push(mailPath({ account: name, view: "inbox", thread: null }));
}

async function onAccountRemoved(): Promise<void> {
  await loadAccounts();
  void refreshSummary();

  const first = accounts.value?.[0]?.name;

  if (first !== undefined && !accounts.value?.some((one) => one.name === place.value?.account)) {
    await router.replace(mailPath({ account: first, view: "inbox", thread: null }));
  }
}

// The browser back from a provider's page finishes the adding this tab started there, and leaves the
// provider's answer out of the address.
async function finishPendingAuthorization(): Promise<void> {
  const query = Object.fromEntries(Object.entries(route.query).filter((pair): pair is [string, string] => typeof pair[1] === "string"));

  try {
    const added = await finishAuthorization(query);

    if (added !== null) await onAccountAdded(added.name);
  } catch (error) {
    island.fail(error, t("mail.error.account_add_failed"));
    await router.replace({ query: {} });
  }
}

onMounted(async () => {
  await finishPendingAuthorization();
  void loadKinds();
  await loadAccounts();

  if (place.value !== null && segments.value.length === 0) {
    await router.replace(mailPath(place.value));
  }
});

onBeforeUnmount(() => {
  if (gathering !== null) clearTimeout(gathering);
});

// What each of the three reads is asked for by name rather than as a list of parts. A watch whose
// source hands back a fresh array is a watch on nothing: the array is a new one every time any
// part of it is read again, so it never compares equal and the read runs on every change of the
// address — opening a conversation would empty the list and read it back, which is the one thing
// the list standing under the conversation is for. A role's view waits for the folders that name it.
const folderPlace = computed(() => JSON.stringify([place.value?.account, accounts.value !== null]));
const listPlace = computed(() => JSON.stringify([place.value?.account, place.value?.view, pageNumber.value, before.value, query.value, unreadOnly.value, folders.value.length > 0]));
const threadPlace = computed(() => JSON.stringify([place.value?.account, place.value?.thread]));

watch(folderPlace, () => {
  folders.value = [];
  labels.value = [];
  settings.value = null;
  forgetCursors();
  void loadFolders();
  void loadSettings();
});

watch(
  listPlace,
  () => {
    conversations.value = null;
    resetSelection();
    void loadList();
  },
  { immediate: true },
);

watch(threadPlace, () => void loadThread(), { immediate: true });

async function openConversation(conversation: MailConversation): Promise<void> {
  // A draft opens in the composer, where it is written on; everything else opens as a thread.
  const first = conversation.messages[0];

  if (place.value?.view === "drafts" && first?.internetMessageId != null) {
    const id = first.internetMessageId;

    try {
      await composer.value?.start(() => api.value.openDraft(id));
    } catch (error) {
      island.fail(error, t("mail.error.draft_open_failed"));
    }

    return;
  }

  focused.value = (conversations.value ?? []).findIndex((one) => one.key === conversation.key);
  go({ thread: conversation.key });
}

async function compose(): Promise<void> {
  try {
    await composer.value?.start(() => api.value.startDraft("new"));
  } catch (error) {
    island.fail(error, t("mail.error.compose_failed"));
  }
}

async function write(kind: "reply" | "reply-all" | "forward", message: MailMessage): Promise<void> {
  try {
    await composer.value?.start(() => api.value.startDraft(kind, message));
  } catch (error) {
    island.fail(error, t("mail.error.compose_failed"));
  }
}

const { onSent } = useMailSending(
  (read) => composer.value?.start(read),
  (account) => {
    if (account === place.value?.account) void refreshAll();
  },
);

function onDraftSaved(account: string): void {
  if (account === place.value?.account && place.value.view === "drafts") void loadList();
}

function onFold(index: number, folded: boolean): void {
  if (index === 0) navFolded.value = folded;
}

function foldNav(folded: boolean): void {
  const panel = sides.value?.panelsRef[0];

  if (folded) panel?.collapse();
  else panel?.expand();
}

// Keys on a desktop (docs/mail.md, 「The screen」). None fires inside a field.
function onKey(event: KeyboardEvent): void {
  if (narrow.value || settingsOpen.value) return;

  const shortcut = shortcutOf(event, movesMail.value);
  const rows = conversations.value ?? [];

  if (shortcut === null) return;

  event.preventDefault();

  const current = rows[focused.value];

  switch (shortcut) {
    case "search":
      list.value?.focusSearch();
      break;
    case "next":
    case "previous": {
      if (rows.length === 0) break;

      focused.value = Math.min(rows.length - 1, Math.max(0, focused.value + (shortcut === "next" ? 1 : -1)));

      const row = rows[focused.value]!;

      if (place.value?.thread !== null) go({ thread: row.key });
      break;
    }
    case "select":
      if (current !== undefined) toggle(current.key);
      break;
    case "star":
      if (current !== undefined) starOne(current);
      break;
    case "trash":
      if (selected.value.size === 0 && current !== undefined) selected.value = new Set([current.key]);
      act(role.value === "trash" || role.value === "junk" ? "delete" : "trash");
      break;
    case "reply":
    case "reply-all":
    case "forward": {
      const last = threadMessages.value?.[threadMessages.value.length - 1];

      if (last !== undefined) void write(shortcut, last);
      break;
    }
  }
}

onMounted(() => window.addEventListener("keydown", onKey));
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));

useHead({ title: computed(() => (title.value === "" ? t("mail.title.screen") : t("mail.title.page_of", { title: title.value }))) });
</script>
