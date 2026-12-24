<template>
  <!-- What the composer holds (docs/mail.md, 「Writing」): from, to, cc and bcc with completion, the
       subject, the body in the mail editor, the attachments, and at the foot the attachment,
       read-receipt and discard buttons with the Send button at the right. Each row's label stands in
       a column of its own, wide enough for the longest of them on one line, and the field takes the
       rest; the cc and bcc rows open from the to row and fold away again when the body is written in
       with nothing in them. While the composer is busy nothing here can be written or pressed, and the
       empty element before the fields holds the focus they had (domain/mail-writing-place.ts). -->
  <div class="flex min-h-0 flex-1 flex-col">
    <span tabindex="-1" class="sr-only" data-focus-hold />
    <div class="flex min-h-0 flex-1 flex-col" :class="props.busy ? 'opacity-60' : ''" :inert="props.busy" :aria-busy="props.busy">
      <div class="flex min-h-10 items-center gap-2 border-b border-default px-3">
        <span :class="MAIL_FIELD_LABEL">{{ $t("mail.label.sender") }}</span>
        <ChoiceSelect
          :model-value="draft.from?.address"
          :items="props.accounts.map((one) => ({ label: one.address, value: one.address }))"
          value-key="value"
          variant="none"
          class="min-w-0 flex-1"
          :aria-label="$t('mail.label.sender')"
          @update:model-value="(value) => emit('from', String(value))"
        />
      </div>

      <MailAddressField v-model="draft.to" :label="$t('mail.label.to')" :api="props.api">
        <UButton v-if="!showCopies" color="neutral" variant="link" :label="$t('mail.label.cc')" :ui="{ base: 'px-0' }" @click="copies = true" />
        <UTooltip v-else-if="!hasCopies" :text="$t('mail.action.cc_collapse')">
          <UButton size="sm" color="neutral" variant="ghost" square icon="i-material-symbols-expand-less" :aria-label="$t('mail.action.cc_collapse')" @click="copies = false" />
        </UTooltip>
      </MailAddressField>
      <template v-if="showCopies">
        <MailAddressField v-model="draft.cc" :label="$t('mail.label.cc')" :api="props.api" />
        <MailAddressField v-model="draft.bcc" :label="$t('mail.label.bcc')" :api="props.api" />
      </template>

      <div class="flex min-h-10 items-center border-b border-default px-3">
        <UInput v-model="draft.subject" variant="none" :placeholder="$t('mail.label.subject')" :aria-label="$t('mail.label.subject')" class="min-w-0 flex-1" :ui="{ base: 'px-0' }" />
      </div>

      <div class="min-h-0 flex-1 overflow-y-auto overscroll-contain">
        <AsyncMailEditor v-model="draft.body" :placeholder="$t('mail.placeholder.body')" class="flex min-h-full flex-col" @focused="foldCopies" @failed="emit('failed', $event)" @rewritten="(before, after) => emit('rewritten', before, after)" />
      </div>

      <ul v-if="draft.attachments.length > 0 || props.uploading" class="flex shrink-0 flex-wrap gap-2 border-t border-default px-3 py-2" :aria-label="$t('mail.label.attachment')">
        <li v-for="(one, index) in draft.attachments" :key="`${one.partId}:${index}`" class="flex max-w-60 items-center gap-2 rounded-md border border-default px-2 py-1 text-sm">
          <UIcon name="i-material-symbols-attach-file" class="size-4 shrink-0 text-muted" />
          <span class="min-w-0 flex-1 truncate">{{ one.name }}</span>
          <span class="shrink-0 tabular-nums text-muted">{{ sizeText(one.size) }}</span>
          <UTooltip :text="$t('mail.action.remove_attachment')">
            <UButton size="sm" color="neutral" variant="ghost" square icon="i-material-symbols-close" :aria-label="$t('mail.action.remove_attachment')" @click="removeAttachment(index)" />
          </UTooltip>
        </li>
        <li v-if="props.uploading" class="flex items-center gap-2 px-2 py-1 text-sm text-muted">
          <UIcon name="i-material-symbols-progress-activity" class="size-4 animate-spin" />
          {{ $t("mail.status.uploading") }}
        </li>
      </ul>

      <p v-if="props.missing > 0" role="status" class="flex shrink-0 items-center gap-2 border-t border-default px-3 py-2 text-sm">
        <UIcon name="i-material-symbols-warning-outline" class="size-4 shrink-0 text-warning" />
        {{ $t("mail.message.pictures_missing", { n: countText(props.missing) }) }}
      </p>
      <div v-if="props.changed !== null" role="alert" class="flex shrink-0 flex-wrap items-center gap-2 border-t border-default px-3 py-2 text-sm">
        <UIcon name="i-material-symbols-warning-outline" class="size-4 shrink-0 text-warning" />
        <p class="min-w-0 flex-1 basis-52">
          {{ $t("mail.message.changed_elsewhere") }}
          <span v-if="props.changed.length > 0" class="block">{{ $t("mail.message.changed_parts", { parts: props.changed.map((part) => $t(PART_LABELS[part])).join(" · ") }) }}</span>
        </p>
        <div class="ms-auto flex flex-wrap items-center justify-end gap-2">
          <UButton size="sm" color="neutral" variant="ghost" :label="$t('mail.action.open_changed')" @click="emit('reopen')" />
          <UButton size="sm" color="neutral" variant="soft" :label="$t('mail.action.keep_written')" @click="emit('keep')" />
        </div>
      </div>
      <p v-if="props.failure !== ''" role="alert" class="shrink-0 px-3 py-2 text-sm text-error">{{ props.failure }}</p>

      <div class="flex shrink-0 items-center gap-1 border-t border-default px-3 py-2">
        <input ref="picker" type="file" multiple class="hidden" @change="onPick" />
        <UTooltip :text="$t('mail.action.attach_file')">
          <UButton color="neutral" variant="ghost" square icon="i-material-symbols-attach-file" :aria-label="$t('mail.action.attach_file')" :disabled="props.changed !== null" @click="picker?.click()" />
        </UTooltip>
        <UTooltip :text="draft.receiptRequested ? $t('mail.action.receipt_off') : $t('mail.action.receipt_on')">
          <UButton
            color="neutral"
            :variant="draft.receiptRequested ? 'soft' : 'ghost'"
            square
            icon="i-material-symbols-mark-email-read-outline"
            :aria-label="draft.receiptRequested ? $t('mail.action.receipt_off') : $t('mail.action.receipt_on')"
            :aria-pressed="draft.receiptRequested"
            @click="draft.receiptRequested = !draft.receiptRequested"
          />
        </UTooltip>
        <UTooltip :text="$t('mail.action.discard_draft')">
          <UButton color="neutral" variant="ghost" square icon="i-material-symbols-delete-outline" :aria-label="$t('mail.action.discard_draft')" @click="emit('discard')" />
        </UTooltip>
        <span v-if="props.status !== ''" class="ms-2 min-w-0 truncate text-sm text-muted">{{ props.status }}</span>
        <UButton class="ms-auto" :label="$t('mail.action.send')" icon="i-material-symbols-send-outline" :loading="props.sending" :disabled="props.uploading || props.switching || props.changed !== null" @click="emit('send')" />
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { countText } from "bmo-ui/app/domain/numbers";

import { MAIL_FIELD_LABEL, sizeText } from "../domain/mail";
import { AsyncMailEditor } from "../domain/mail-editor-load";

import type { MailApi } from "../domain/mail-api";
import type { DraftPart } from "../domain/mail-draft";
import type { Draft, MailAccount } from "../../shared/mail";

const props = defineProps<{
  accounts: MailAccount[];
  api: MailApi;
  sending: boolean;
  // Whether what would be written now is lost: the mail is going, the composer is closing, or the draft is read again.
  busy: boolean;
  // Whether a file is being attached; sending waits until it is.
  uploading: boolean;
  // Whether the draft is being moved to another account to send from; sending waits until it is.
  switching: boolean;
  status: string;
  failure: string;
  // How many pictures the body shows that the draft does not hold.
  missing: number;
  // What another client changed of the draft since it was last read here, which the person settles before anything
  // is saved or sent; null where nothing was.
  changed: DraftPart[] | null;
}>();

const PART_LABELS: Record<DraftPart, string> = {
  recipients: "mail.label.recipients",
  subject: "mail.label.subject",
  body: "mail.label.body",
  attachments: "mail.label.attachment",
};

const emit = defineEmits<{
  send: [];
  discard: [];
  from: [address: string];
  // Files chosen to attach; the composer posts them to the draft one at a time.
  attach: [files: File[]];
  failed: [reason: string];
  // The editor put the body into its own form (`MailEditor`).
  rewritten: [before: string, after: string];
  // The two ways on from a draft changed elsewhere: what is written here kept, or the changed draft opened.
  keep: [];
  reopen: [];
}>();

const draft = defineModel<Draft>({ required: true });

const copies = ref(false);
// The cc and bcc rows stand open while they hold anything, whoever opened them: a draft reopened with
// a copy on it shows that copy, and one that has been written into is never folded away under it.
const hasCopies = computed(() => draft.value.cc.length > 0 || draft.value.bcc.length > 0);
const showCopies = computed(() => copies.value || hasCopies.value);
const picker = useTemplateRef<HTMLInputElement>("picker");

// Writing the body folds empty copy fields away again, the way every mail client closes them.
function foldCopies(): void {
  if (!hasCopies.value) {
    copies.value = false;
  }
}

function onPick(event: Event): void {
  const input = event.target as HTMLInputElement;
  const files = [...(input.files ?? [])];

  input.value = "";

  if (files.length > 0) {
    emit("attach", files);
  }
}

function removeAttachment(index: number): void {
  draft.value = { ...draft.value, attachments: draft.value.attachments.filter((_, at) => at !== index) };
}
</script>
