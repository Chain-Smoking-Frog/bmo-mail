import { useIsland } from "bmo-ui/app/domain/island";
import { useBackClose } from "bmo-ui/app/domain/layers";
import { countText } from "bmo-ui/app/domain/numbers";

import { messagesOf, ROLE_ICONS, ROLE_LABELS, selectBy } from "./mail";
import { roleFolder } from "./mail-api";

import type { MailListAction } from "../components/MailList.vue";
import type { MoveTarget, SelectKind } from "./mail";
import type { MailApi } from "./mail-api";
import type { MailConversation, MailFolder, MailLabel, MailMessage } from "../../shared/mail";
import type { Ref } from "vue";

// What the mail screen's actions stand on.
export interface MailActionsScreen {
  api: Ref<MailApi>;
  conversations: Ref<MailConversation[] | null>;
  folders: Ref<MailFolder[]>;
  labels: Ref<MailLabel[]>;
  // The one folder the view reads, none where it reads across folders.
  openFolder: Ref<MailFolder | null>;
  // Whether the open account's mailbox moves mail between folders.
  movesMail: Ref<boolean>;
  // The open account's own address.
  address: Ref<string>;
  // The conversation open beside the list.
  thread: Ref<string | null>;
  narrow: Ref<boolean>;
  closeThread: () => void;
  refreshAll: () => Promise<void>;
  reloadThread: () => Promise<void>;
}

// Choosing rows of the list, and what is done to the chosen mail and to a single message (docs/mail.md,
// 「The screen」).
export function useMailActions(screen: MailActionsScreen) {
  const { api, conversations } = screen;
  const { t } = useI18n();
  const island = useIsland(t);

  const selected = ref(new Set<string>());
  const focused = ref(-1);
  const choosing = ref(false);
  const spamAsk = ref(false);
  const spamSenders = ref(false);
  const acting = ref(false);
  const markingRead = ref(false);

  const moveTargets = computed<MoveTarget[]>(() => [
    ...(["inbox", "trash"] as const).flatMap((one) => {
      const folderName = roleFolder(screen.folders.value, one);

      return folderName === null ? [] : [{ key: one, label: t(ROLE_LABELS[one]), icon: ROLE_ICONS[one], folderName }];
    }),
    ...screen.folders.value.filter((one) => one.role === null).map((one) => ({ key: `folder:${one.name}`, label: one.shortName, icon: "i-material-symbols-folder-outline", folderName: one.name })),
  ]);

  // Mark-all-read over the whole folder standing open, whatever page of it the list has read. What is chosen
  // is read by the toolbar's own mark-read.
  async function readAll(): Promise<void> {
    const folder = screen.openFolder.value;

    if (folder === null || markingRead.value) return;

    markingRead.value = true;

    try {
      const unread = folder.unreadCount;

      await api.value.readFolder(folder.name);
      island.say({ title: unread === 0 ? t("mail.status.no_unread") : t("mail.message.marked_read", { n: countText(unread) }), tone: unread === 0 ? "info" : "success" });
      await screen.refreshAll();
    } catch (error) {
      island.fail(error, t("mail.error.mark_read_failed"));
    } finally {
      markingRead.value = false;
    }
  }

  // What was chosen and focused belongs to the list it was chosen in.
  function resetSelection(): void {
    selected.value = new Set();
    focused.value = -1;
    choosing.value = false;
  }

  // Drops from the selection what a list read again no longer holds.
  function keepListed(listed: MailConversation[]): void {
    const keys = new Set(listed.map((one) => one.key));

    selected.value = new Set([...selected.value].filter((key) => keys.has(key)));
  }

  function toggle(key: string): void {
    const next = new Set(selected.value);

    if (next.has(key)) next.delete(key);
    else next.add(key);

    selected.value = next;

    if (screen.narrow.value && next.size === 0) choosing.value = false;
  }

  // A finger held on a row starts choosing, with that row chosen; one held while the list is already
  // choosing adds it to what is chosen, which is where a drag from it carries on.
  function hold(key: string): void {
    selected.value = choosing.value ? new Set([...selected.value, key]) : new Set([key]);
    choosing.value = true;
  }

  function stopChoosing(): void {
    choosing.value = false;
    selected.value = new Set();
  }

  // Choosing is a state the screen enters, so Back leaves it.
  useBackClose(choosing, stopChoosing);

  function selectKind(kind: SelectKind): void {
    selected.value = selectBy(kind, conversations.value ?? []);
  }

  function chosenMessages(): MailMessage[] {
    return messagesOf(selected.value, conversations.value ?? []);
  }

  // A change of place empties the selection, since what was chosen has left the list; a change of
  // state or of labels keeps it, so the next action can go to the same messages.
  async function perform(work: () => Promise<unknown>, fallback: string, done?: string, keep = false): Promise<void> {
    acting.value = true;

    try {
      await work();

      if (done !== undefined) island.say({ title: done, tone: "success" });

      if (!keep) {
        selected.value = new Set();
        choosing.value = false;
      }

      await screen.refreshAll();
    } catch (error) {
      island.fail(error, fallback);
    } finally {
      acting.value = false;
    }
  }

  // Whether the conversation open beside the list is among what an action moves away.
  function leavesOpenThread(): boolean {
    return screen.thread.value !== null && selected.value.has(screen.thread.value);
  }

  // The folder of a role, or a refusal said where the mailbox has none.
  function folderOf(one: "inbox" | "junk" | "trash"): string {
    const name = roleFolder(screen.folders.value, one);

    if (name === null) throw new Error(t("mail.error.no_role_folder"));

    return name;
  }

  function act(action: MailListAction): void {
    const messages = chosenMessages();

    if (messages.length === 0) return;

    const leaving = leavesOpenThread();
    const after = () => {
      if (leaving) screen.closeThread();
    };

    switch (action) {
      case "read":
        void perform(() => api.value.markRead(messages, true), t("mail.error.mark_read_failed"), undefined, true);
        break;
      case "unread":
        void perform(() => api.value.markRead(messages, false), t("mail.error.mark_unread_failed"), undefined, true);
        break;
      case "star":
        void perform(() => api.value.star(messages, true), t("mail.error.star_failed"), undefined, true);
        break;
      case "unstar":
        void perform(() => api.value.star(messages, false), t("mail.error.unstar_failed"), undefined, true);
        break;
      case "trash":
        void perform(() => api.value.changeAll(messages, { folderName: folderOf("trash") }), t("mail.error.trash_failed"), t("mail.message.trashed")).then(after);
        break;
      case "delete":
        void perform(() => api.value.deleteForever(messages), t("mail.error.delete_failed"), t("mail.message.deleted")).then(after);
        break;
      case "spam":
        spamSenders.value = false;
        spamAsk.value = true;
        break;
      case "not-spam":
        void perform(() => api.value.reportNotSpam(messages, folderOf("inbox")), t("mail.error.not_spam_failed"), t("mail.message.not_spam")).then(after);
        break;
    }
  }

  // The senders of the chosen conversations, the account itself never among them.
  const spamAddresses = computed(() => {
    const chosen = (conversations.value ?? []).filter((one) => selected.value.has(one.key));

    return [...new Set(chosen.flatMap((one) => one.from.map((person) => person.address)))].filter((one) => one !== screen.address.value);
  });

  async function confirmSpam(): Promise<void> {
    const messages = chosenMessages();
    const senders = spamSenders.value ? spamAddresses.value : [];
    const leaving = leavesOpenThread();

    await perform(
      async () => {
        await api.value.reportSpam(messages, folderOf("junk"));

        if (senders.length > 0) await api.value.addSpamSenders(senders);

        // Closed before the selection empties, so the dialog never reads a count of none on its way out.
        spamAsk.value = false;
      },
      t("mail.error.spam_failed"),
      t("mail.message.reported_spam"),
    );

    if (leaving) screen.closeThread();
  }

  function moveTo(target: MoveTarget): void {
    const messages = chosenMessages();
    const leaving = leavesOpenThread();

    void perform(() => api.value.changeAll(messages, { folderName: target.folderName }), t("mail.error.move_failed"), t("mail.message.moved_to", { name: target.label })).then(() => {
      if (leaving) screen.closeThread();
    });
  }

  // The nav's views chosen mail may be dropped on from a wide list: the places it can move to, where the
  // open account moves mail, and the labels.
  const dropViews = computed(() => [...(screen.movesMail.value ? moveTargets.value.map((one) => one.key) : []), ...screen.labels.value.map((one) => `label:${one.id}`)]);

  // Chosen mail dropped on a nav row: moved to that folder, or given that label.
  function droppedOn(view: string): void {
    if (view.startsWith("label:")) {
      labelSelected(view.slice("label:".length), true);

      return;
    }

    const target = moveTargets.value.find((one) => one.key === view);

    if (target !== undefined) moveTo(target);
  }

  function labelSelected(id: string, on: boolean): void {
    const messages = chosenMessages();

    void perform(() => api.value.changeAll(messages, on ? { addLabels: [id] } : { removeLabels: [id] }), t("mail.error.label_failed"), undefined, true);
  }

  function starOne(conversation: MailConversation): void {
    void perform(() => api.value.star(conversation.messages, !conversation.flagged), t("mail.error.star_change_failed"), undefined, true);
  }

  // A read receipt sent, or declined by marking the message answered without sending one.
  async function answerReceipt(message: MailMessage, send: boolean, done: () => void): Promise<void> {
    try {
      if (send) {
        await api.value.sendReceipt(message);
        island.say({ title: t("mail.message.receipt_sent"), tone: "success" });
      } else {
        await api.value.change(message, { add: ["$MDNSent"] });
      }

      await screen.reloadThread();
    } catch (error) {
      island.fail(error, t("mail.error.receipt_failed"));
    } finally {
      done();
    }
  }

  return {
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
  };
}
