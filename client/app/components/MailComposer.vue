<template>
  <!-- The composer (docs/mail.md, 「Writing」 and 「The screen」). On a desktop it is a panel docked at
       the bottom right with minimise, maximise and close buttons; maximise makes it a centred large
       modal. On a phone it is a full-height drawer. The draft is saved a few seconds after the writing
       stops and again when it closes; the Send button sends it, and it waits out the undo span while the
       page offers to take it back. A draft another client changed meanwhile is neither saved over nor sent
       until the person says which of the two stands. -->
  <UDrawer v-if="props.narrow" :key="drawn" :open="open" :ui="{ content: 'h-[100dvh]', container: 'flex min-h-0 flex-1 flex-col p-0 gap-0 overflow-hidden', header: 'w-full', body: 'flex min-h-0 flex-1 flex-col' }" handle-only :content="HELD_OPEN" @release="onRelease" @update:open="onOpen">
    <template #header>
      <div class="flex w-full items-center gap-2 border-b border-default px-4 py-3">
        <h2 class="min-w-0 flex-1 truncate text-lg font-semibold">{{ title }}</h2>
        <UTooltip :text="$t('common.action.close')">
          <UButton color="neutral" variant="ghost" square icon="i-material-symbols-close" :aria-label="$t('common.action.close')" @click="close" />
        </UTooltip>
      </div>
    </template>
    <template #body>
      <MailComposeForm ref="form" v-model="draft" v-bind="formProps" @focusin="place.note" @send="send" @discard="discard" @from="switchFrom" @attach="attach" @failed="failure = $event" @rewritten="onRewritten" @keep="keepWritten" @reopen="openChanged" />
    </template>
  </UDrawer>

  <UModal v-else-if="maximized" :open="open" :content="HELD_OPEN" :ui="{ content: 'sm:max-w-5xl h-[85dvh] flex flex-col', body: 'flex min-h-0 flex-1 flex-col p-0 sm:p-0' }" @update:open="onOpen">
    <template #header>
      <div class="flex w-full items-center gap-2">
        <h2 class="min-w-0 flex-1 truncate text-lg font-semibold">{{ title }}</h2>
        <UTooltip :text="$t('mail.action.minimize')">
          <UButton color="neutral" variant="ghost" square icon="i-material-symbols-minimize" :aria-label="$t('mail.action.minimize')" @click="minimize" />
        </UTooltip>
        <UTooltip :text="$t('mail.action.shrink')">
          <UButton color="neutral" variant="ghost" square icon="i-material-symbols-close-fullscreen" :aria-label="$t('mail.action.shrink')" @click="maximized = false" />
        </UTooltip>
        <UTooltip :text="$t('common.action.close')">
          <UButton color="neutral" variant="ghost" square icon="i-material-symbols-close" :aria-label="$t('common.action.close')" @click="close" />
        </UTooltip>
      </div>
    </template>
    <template #body>
      <MailComposeForm ref="form" v-model="draft" v-bind="formProps" @focusin="place.note" @send="send" @discard="discard" @from="switchFrom" @attach="attach" @failed="failure = $event" @rewritten="onRewritten" @keep="keepWritten" @reopen="openChanged" />
    </template>
  </UModal>

  <!-- The docked panel stands on the page body itself, clear of the layout that sizes the page's
       own parts, and takes no stacking order of its own: it stands over the app's root, which comes
       before it in the body, and under whatever the component library floats there while it is open —
       its own selects' lists and menus, a dialog — which comes after it. -->
  <Teleport v-else-if="open" to="body">
  <section
    class="fixed right-4 bottom-0 flex w-[576px] max-w-[calc(100vw-2rem)] flex-col overflow-hidden rounded-t-lg border border-b-0 border-default bg-default shadow-xl"
    :class="minimized ? '' : 'h-[min(640px,85dvh)]'"
    :aria-label="$t('mail.action.compose')"
  >
    <div class="flex h-10 shrink-0 items-center gap-1 border-b border-default bg-elevated px-3">
      <button type="button" class="min-w-0 flex-1 truncate text-start text-sm font-semibold" @click="minimized = !minimized">{{ title }}</button>
      <UTooltip :text="minimized ? $t('mail.action.expand') : $t('mail.action.minimize')">
        <UButton color="neutral" variant="ghost" size="sm" square :icon="minimized ? 'i-material-symbols-expand-less' : 'i-material-symbols-minimize'" :aria-label="minimized ? $t('mail.action.expand') : $t('mail.action.minimize')" @click="minimized = !minimized" />
      </UTooltip>
      <UTooltip :text="$t('mail.action.maximize')">
        <UButton color="neutral" variant="ghost" size="sm" square icon="i-material-symbols-open-in-full" :aria-label="$t('mail.action.maximize')" @click="maximize" />
      </UTooltip>
      <UTooltip :text="$t('common.action.close')">
        <UButton color="neutral" variant="ghost" size="sm" square icon="i-material-symbols-close" :aria-label="$t('common.action.close')" @click="close" />
      </UTooltip>
    </div>
    <MailComposeForm ref="form" v-show="!minimized" v-model="draft" v-bind="formProps" @focusin="place.note" @send="send" @discard="discard" @from="switchFrom" @attach="attach" @failed="failure = $event" @rewritten="onRewritten" @keep="keepWritten" @reopen="openChanged" />
  </section>
  </Teleport>
</template>

<script setup lang="ts">
import { askDiscard } from "bmo-ui/app/domain/form-save";
import { useBackClose } from "bmo-ui/app/domain/layers";
import { countText } from "bmo-ui/app/domain/numbers";
import { askQuestion } from "bmo-ui/app/domain/question";
import { mailFailure, refusalCode } from "../domain/mail-refusals";
import { mailApi } from "../domain/mail-api";
import { changedParts, receiptWritten, stillAsked, stillShown } from "../domain/mail-draft";
import { stillHeld, withPictureData, withPictureNames } from "../domain/mail-pictures";
import { useWritingPlace } from "../domain/mail-writing-place";

import type { Draft, DraftPatch, MailAccount, MailSend } from "../../shared/mail";
import type { Ref } from "vue";

const { t } = useI18n();
const props = defineProps<{ accounts: MailAccount[]; narrow: boolean }>();

const emit = defineEmits<{
  // The draft is sent and waits out the account's undo span; the page offers to take it back.
  sent: [account: string, send: MailSend];
  // A draft was saved or thrown away, which moves the Drafts folder.
  saved: [account: string];
}>();

// How long the writing rests before the draft is saved.
const SAVE_AFTER_MS = 3_000;

// A half-written message is not thrown away by a press beside it, so the drawer and the modal
// refuse a press outside themselves and the drawer is dragged shut by its grabber alone. What
// they do not refuse is Esc, which is how the back gesture closes whatever stands on top of the
// screen (docs/web.md, 「The back gesture」) — the draft is saved on its way out either way. Every way
// out reaches `close`, which may keep the composer standing, so their open state is never bound both ways.
const HELD_OPEN = { onInteractOutside: (event: Event) => event.preventDefault() };

const open = ref(false);
// The drawer goes as it is dragged shut, whatever `open` holds, and comes back only as one drawn anew: this counts
// the drawings.
const drawn = ref(0);
let draggedShut = false;
const minimized = ref(false);
const maximized = ref(false);
const draft = ref<Draft | null>(null) as Ref<Draft>;
const sending = ref(false);
// The composer is on its way out: what is written is being saved, or its draft thrown away.
const closing = ref(false);
// The draft is being read again, to take the place of what is written here.
const reading = ref(false);
// While any of the three lasts, what is written would not go with the mail or would be thrown away unseen.
const busy = computed(() => sending.value || closing.value || reading.value);
const place = useWritingPlace(useTemplateRef<{ $el: HTMLElement }>("form"), busy, open);
// How many times files were given to attach and are not all attached or refused yet: until then the mail would go
// without them.
const uploads = ref(0);
// How many changes of the account to send from are asked and not done: until then the mail would go from the old one.
const switches = ref(0);
const status = ref("");
const failure = ref("");
// The service's last answer of the draft: every write names its revision.
const seen = shallowRef<Draft | null>(null);
// The draft as it stands on the server where another client changed what a person wrote of it since `seen`. Nothing
// is saved or sent until the person says which of the two stands.
const changed = shallowRef<Draft | null>(null);
// Each draft's last answer taken on here, by its place in the order of them all.
const takenOn = new Map<string, number>();
let answers = 0;
// What the screen held when it was last saved or opened, so an untouched draft is never saved; null where a save is
// owed whatever the screen holds.
let savedText: string | null = null;
let timer: ReturnType<typeof setTimeout> | null = null;
// Every write of the draft — a save, a file attached — waits for the one before it: each answers the draft
// as it now stands on the server, and two at once would each save over the other.
let writing: Promise<unknown> = Promise.resolve();

// The account the draft lives in, as the service names it; a draft of an account that no longer stands is
// refused there as not found.
const account = computed(() => draft.value?.accountName ?? "");
const api = computed(() => mailApi(account.value));
const title = computed(() => (draft.value?.subject ?? "").trim() || t("mail.title.new_mail"));
const formProps = computed(() => ({
  accounts: props.accounts,
  api: api.value,
  sending: sending.value,
  busy: busy.value,
  uploading: uploads.value > 0,
  switching: switches.value > 0,
  status: status.value,
  failure: failure.value,
  missing: seen.value?.missingPictures.length ?? 0,
  changed: seen.value === null || changed.value === null ? null : changedParts(seen.value, changed.value),
}));

// The docked panel is drawn by this screen rather than by the component library, so it is not
// among what the back gesture finds on the page by itself and says here that it stands. The gesture lets go of
// what it closes, so a panel that is closing does not stand, and one kept open stands anew.
const docked = computed({
  get: () => open.value && !closing.value && !props.narrow && !maximized.value,
  set: (value: boolean) => {
    if (!value) void close();
  },
});
useBackClose(docked);

// What of the draft a save writes.
function patchOf(value: Draft): DraftPatch {
  return { to: value.to, cc: value.cc, bcc: value.bcc, subject: value.subject, body: value.body, attachments: value.attachments, receiptRequested: value.receiptRequested };
}

function snapshot(value: Draft): string {
  return JSON.stringify(patchOf(value));
}

function written(): boolean {
  return savedText === null || snapshot(draft.value) !== savedText;
}

// Runs one write of the draft after the writes before it.
function write<T>(work: () => Promise<T>): Promise<T> {
  const done = writing.then(work);

  writing = done.catch(() => undefined);

  return done;
}

function draftKey(one: Draft): string {
  return JSON.stringify([one.accountName, one.id]);
}

function takeOn(answer: Draft): void {
  seen.value = answer;
  answers += 1;
  takenOn.set(draftKey(answer), answers);
}

// The revision every write names. A draft is taken on from a read or from a write that named one, whose answers
// always hold it.
function revision(): string {
  const read = seen.value?.revision;

  if (typeof read !== "string") throw new Error("the draft's answer holds no revision");

  return read;
}

// Takes on a write's answer, whatever was written meanwhile: its attachments, its read-receipt switch, and of the
// pictures held before the write those it still holds, which the next save names. `before` is what the write was made on.
function stands(answer: Draft, before: Pick<Draft, "attachments" | "receiptRequested">): void {
  takeOn(answer);
  draft.value = {
    ...draft.value,
    pictures: stillHeld(draft.value.pictures, answer),
    attachments: stillShown(draft.value.attachments, before.attachments, answer.attachments),
    receiptRequested: stillAsked(draft.value.receiptRequested, before.receiptRequested, answer.receiptRequested),
    changedAt: answer.changedAt,
  };
}

// Saves what is written and not saved yet, inside the queue of writes. A picture the draft holds is named; any other
// goes as its bytes.
async function saveWritten(): Promise<void> {
  if (!written()) return;

  const { attachments, receiptRequested } = draft.value;
  const sent = patchOf(draft.value);
  const saved = await api.value.saveDraft(draft.value.id, revision(), {
    ...sent,
    body: withPictureNames(draft.value.body, draft.value.pictures),
    receiptRequested: receiptWritten(receiptRequested, seen.value!.receiptRequested),
  });

  savedText = JSON.stringify({ ...sent, attachments: saved.attachments, receiptRequested: saved.receiptRequested });
  stands(saved, { attachments, receiptRequested });
}

// Runs work that names the revision last seen, inside the queue of writes. Refused because the draft changed, the
// draft is read again: where only its pictures came or went, what the screen holds is owed a save, which brings them
// back, and the work runs once more; anything else is left to the person.
async function held<T>(work: () => Promise<T>): Promise<T> {
  for (let again = false; ; again = true) {
    try {
      return await work();
    } catch (error) {
      if (refusalCode(error) !== "draft-changed" || seen.value === null) throw error;

      const now = await api.value.openDraft(draft.value.id).catch(() => null);

      if (now === null) throw error;

      if (again || changedParts(seen.value, now).length > 0) {
        changed.value = now;

        throw error;
      }

      const before = seen.value;

      takeOn(now);
      savedText = null;
      draft.value = {
        ...draft.value,
        pictures: now.pictures,
        attachments: stillShown(draft.value.attachments, before.attachments, now.attachments),
        receiptRequested: stillAsked(draft.value.receiptRequested, before.receiptRequested, now.receiptRequested),
      };
    }
  }
}

// How many sends and files have failed, and why the last did: a composer asked to close meanwhile stays to say so.
let failures = 0;
let lastFailure = "";

function fail(reason: string): void {
  failures += 1;
  lastFailure = reason;
  failure.value = reason;
}

// What became of a save.
type Outcome = "saved" | "failed" | "changed";

function refused(error: unknown, fallback: string): Outcome {
  // The composer's own notice says it, with the two ways on.
  failure.value = changed.value === null ? mailFailure(t, error, fallback) : "";

  return refusalCode(error) === "draft-changed" ? "changed" : "failed";
}

// Saves, inside the queue of writes, saying how it went.
async function saveSaying(): Promise<Outcome> {
  if (!written()) return "saved";
  if (changed.value !== null) return "changed";

  status.value = t("mail.status.saving");

  try {
    await held(saveWritten);
    status.value = t("mail.status.draft_saved");
    failure.value = "";
    emit("saved", account.value);

    return "saved";
  } catch (error) {
    status.value = "";

    return refused(error, t("mail.error.draft_failed"));
  }
}

function save(): Promise<Outcome> {
  return write(saveSaying);
}

function saveLater(): void {
  timer = setTimeout(() => void save(), SAVE_AFTER_MS);
}

watch(
  draft,
  () => {
    if (timer !== null) clearTimeout(timer);

    if (open.value && changed.value === null && written()) {
      status.value = "";
      saveLater();
    }
  },
  { deep: true },
);

// The editor's own form of the body is not writing: a body that stood as it was last saved still does.
function onRewritten(before: string, after: string): void {
  if (savedText === null) return;

  const kept = JSON.parse(savedText) as DraftPatch;

  if (kept.body === before) savedText = JSON.stringify({ ...kept, body: after });
}

// Puts a draft just read on the screen.
function show(read: Draft): void {
  if (timer !== null) clearTimeout(timer);

  takeOn(read);
  changed.value = null;
  draft.value = { ...read, body: withPictureData(read.body, read.pictures) };
  savedText = snapshot(draft.value);
  status.value = "";
  failure.value = "";
}

// Closes the composer that is open, saved, and waits for its last write. Answers false where it stays open. Looked at
// again after the wait, since another draft may have been opened meanwhile.
async function cleared(): Promise<boolean> {
  do {
    if (open.value) await close();
    if (open.value) return false;

    await writing;
  } while (open.value);

  return true;
}

// Opens the composer on a draft the service holds or starts, read once the one already open is saved, as one
// composer stands at a time; where that one stays open, nothing is read or started. One opened while the draft was
// read gives way the same, or stays; one that stands on this very draft is left as it is. Answers whether the draft
// is open.
async function start(read: () => Promise<Draft>): Promise<boolean> {
  if (!(await cleared())) return false;

  let asked = answers;
  let found = await read();
  let replacing = false;
  // Whether the draft was answered here since it was asked for, as one opened twice is: what was read may be older.
  const outrun = () => (takenOn.get(draftKey(found)) ?? 0) > asked;

  do {
    while (outrun()) {
      if (open.value && draftKey(draft.value) === draftKey(found)) return true;

      asked = answers;
      found = await mailApi(found.accountName).openDraft(found.id);
    }

    replacing ||= open.value;

    if (!(await cleared())) return false;
  } while (outrun());

  show(found);
  minimized.value = false;
  maximized.value = false;
  open.value = true;

  // A phone has no shortcuts, and a focus there would bring its keyboard up unasked.
  if (replacing && !props.narrow) {
    await nextTick();
    place.enter();
  }

  return true;
}

// The composer kept standing on its way out, unfolded where the reason is read; a drawer dragged shut is drawn anew.
async function stay(): Promise<void> {
  minimized.value = false;
  if (draggedShut) drawn.value += 1;
  await nextTick();
}

let leaving: Promise<void> | null = null;

// Every way out of the composer but throwing the draft away, asked again while one of them is on its way.
function close(): Promise<void> {
  if (leaving === null && closing.value) return Promise.resolve();

  leaving ??= leave().finally(() => (leaving = null));

  return leaving;
}

// What is written and could not be saved is on this screen alone, so the composer stays with it. It stays too where a
// send or a file on its way as it was asked to close failed, or the person would take it for gone.
async function leave(): Promise<void> {
  if (timer !== null) clearTimeout(timer);

  const before = failures;

  closing.value = true;

  try {
    const outcome = await save();

    if (outcome === "saved" && failures === before) {
      open.value = false;
    } else {
      // A save that went well cleared the reason.
      if (outcome === "saved") failure.value = lastFailure;

      await stay();
    }
  } finally {
    draggedShut = false;
    closing.value = false;
  }
}

// The drawer's grabber let go: the drawer stands, or goes and says so through its open state next.
function onRelease(standing: boolean): void {
  draggedShut = !standing;
}

function onOpen(standing: boolean): void {
  if (!standing) void close();
}

// What is written here kept over what changed elsewhere, every attachment there kept with it. Nothing is sent.
async function keepWritten(): Promise<void> {
  await write(async () => {
    const now = changed.value;

    if (now === null || seen.value === null) return;

    const receiptRequested = stillAsked(draft.value.receiptRequested, seen.value.receiptRequested, now.receiptRequested);

    takeOn(now);
    changed.value = null;
    savedText = null;
    draft.value = { ...draft.value, pictures: now.pictures, attachments: now.attachments, receiptRequested };
    await saveSaying();
  });
}

// The draft as it was changed elsewhere, in place of what is written here.
async function openChanged(): Promise<void> {
  reading.value = true;

  try {
    if (written() && !(await askDiscard(t))) return;

    await write(async () => show(await api.value.openDraft(draft.value.id)));
  } catch (error) {
    failure.value = mailFailure(t, error, t("mail.error.draft_open_failed"));
  } finally {
    reading.value = false;
  }
}

function minimize(): void {
  maximized.value = false;
  minimized.value = true;
}

function maximize(): void {
  minimized.value = false;
  maximized.value = true;
}

// Each file posted to the draft in turn, what is written saved before it; the draft the service answers carries it
// as a part of its own.
async function attach(files: File[]): Promise<void> {
  if (timer !== null) clearTimeout(timer);

  uploads.value += 1;

  try {
    await write(async () => {
      for (const file of files) {
        await held(async () => {
          await saveWritten();

          const before = seen.value!;
          const answer = await api.value.attach(draft.value.id, revision(), file);

          savedText = JSON.stringify({ ...JSON.parse(savedText ?? "{}"), attachments: answer.attachments, receiptRequested: answer.receiptRequested });
          stands(answer, before);
        });
      }
    });
    emit("saved", account.value);
  } catch (error) {
    fail(changed.value === null ? mailFailure(t, error, t("mail.error.attach_failed")) : t("mail.error.attach_failed"));
  } finally {
    uploads.value -= 1;
  }
}

// Whether the composer closes over writing that could be neither saved nor thrown away with its draft.
function askLosing(): Promise<boolean> {
  return askQuestion({ title: t("mail.title.close_unsaved"), effect: t("mail.message.close_unsaved"), confirm: t("mail.action.close_unsaved") });
}

// Throws the draft away; answers whether it is gone, as one another client deleted already is.
async function throwAway(id: string): Promise<boolean> {
  try {
    await write(() => api.value.discardDraft(id));
  } catch (error) {
    if (refusalCode(error) !== "not-found") return false;
  }

  emit("saved", account.value);

  return true;
}

// Throws the draft away and closes. With nothing unsaved the composer goes at once, and a draft that could not be thrown
// away stays in the Drafts folder; writing on this screen alone waits for the draft to be gone, and where it is not,
// goes only as the person says so.
async function discard(): Promise<void> {
  if (timer !== null) clearTimeout(timer);

  const { id } = draft.value;

  if (!written()) {
    open.value = false;
    await throwAway(id);

    return;
  }

  closing.value = true;

  try {
    if (!(await throwAway(id)) && !(await askLosing())) {
      if (changed.value === null) saveLater();

      return await stay();
    }

    savedText = snapshot(draft.value);
    open.value = false;
  } finally {
    draggedShut = false;
    closing.value = false;
  }
}

// Another account to send from: a draft lives in one account's mailbox, so a new one is started there with
// everything written so far, and the first one thrown away. A file attached stays a part of the first
// draft's message and is not carried over, which the composer says.
async function switchFrom(address: string): Promise<void> {
  const target = props.accounts.find((one) => one.address === address);

  if (target === undefined) return;

  switches.value += 1;

  try {
    await write(async () => {
      const before = draft.value;

      if (target.address === before.from?.address || changed.value !== null || seen.value === null) return;

      const now = await api.value.openDraft(before.id);

      if (changedParts(seen.value, now).length > 0) {
        changed.value = now;

        return;
      }

      const sender = mailApi(target.name);
      const shown = draft.value.receiptRequested;
      const sent = { ...patchOf(draft.value), attachments: [], receiptRequested: stillAsked(shown, seen.value.receiptRequested, now.receiptRequested) };
      const left = now.attachments.length > 0;
      const started = await sender.startDraft("new");
      const moved = await sender.saveDraft(started.id, started.revision!, sent);

      await api.value.discardDraft(before.id).catch(() => undefined);
      savedText = JSON.stringify(sent);
      takeOn(moved);
      // The body moved with its pictures' bytes, which the editor keeps.
      draft.value = {
        ...moved,
        ...patchOf(draft.value),
        attachments: [],
        pictures: [],
        receiptRequested: stillAsked(draft.value.receiptRequested, shown, moved.receiptRequested),
      } as Draft;
      failure.value = left ? t("mail.message.attachments_left") : "";
    });
  } catch (error) {
    failure.value = mailFailure(t, error, t("mail.error.draft_failed"));
  } finally {
    switches.value -= 1;
  }
}

// Whether a mail goes without the pictures its draft lacks.
function askWithout(count: number): Promise<boolean> {
  return askQuestion({ title: t("mail.title.send_without_pictures", { n: countText(count) }), effect: t("mail.message.send_without_pictures"), confirm: t("mail.action.send") });
}

async function send(): Promise<void> {
  if (draft.value.to.length + draft.value.cc.length + draft.value.bcc.length === 0) {
    failure.value = t("mail.error.recipient_needed");

    return;
  }

  if (timer !== null) clearTimeout(timer);

  sending.value = true;
  failure.value = "";

  // Whether the service was asked to send: a call that got no answer may have been carried out all the same.
  let asked = false;

  try {
    const made = await write(async () => {
      if (changed.value !== null) return null;

      const accepted = new Set<string>();

      return held(async () => {
        asked = false;
        await saveWritten();

        const missing = seen.value?.missingPictures ?? [];
        const untold = missing.filter((name) => !accepted.has(name));

        if (untold.length > 0) {
          if (!(await askWithout(missing.length))) return null;

          for (const name of missing) accepted.add(name);
        }

        asked = true;

        return api.value.send(draft.value.id, revision(), missing);
      });
    });

    if (made === null) return;

    // The service holds the send now; nothing of it is saved again as the composer closes.
    savedText = snapshot(draft.value);
    open.value = false;
    emit("sent", account.value, made);
  } catch (error) {
    refused(error, t(asked ? "mail.error.send_unanswered" : "mail.error.not_sent"));
    fail(failure.value);
  } finally {
    sending.value = false;
  }
}

onBeforeUnmount(() => {
  if (timer !== null) clearTimeout(timer);
});

defineExpose({ start });
</script>
