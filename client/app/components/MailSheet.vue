<template>
  <!-- A sheet of the mail screen over a form: a drawer on a phone, a modal where there is room. While the form
       holds changes every way of closing it asks first (bmo-ui's docs/components.md, "Forms"). The drawer and the
       modal are left to dismiss themselves and every leave reaches the guard through their open state alone, so
       the open state is never bound both ways: an outside focus they hold off on their own, such as a select
       handing the focus back to its control, is no request to leave and asks nothing. -->
  <UDrawer v-if="narrow" :open="open" :title="title" :ui="FULL_SHEET" @update:open="onOpen">
    <template #body>
      <slot />
    </template>
  </UDrawer>
  <UModal
    v-else
    :open="open"
    :title="title"
    :description="description"
    :ui="{ content: `${width} h-[85dvh] flex flex-col`, body: 'flex min-h-0 flex-1 flex-col p-0 sm:p-0' }"
    @update:open="onOpen"
  >
    <template #close="{ ui }">
      <!-- Pressed, it reaches the guard through the modal's own close alone, so it asks only once. -->
      <ShellClose :class="ui.close()" />
    </template>
    <template #body>
      <slot />
    </template>
  </UModal>
</template>

<script setup lang="ts">
import { useCloseGuard } from "bmo-ui/app/domain/form-save";
import { FULL_SHEET } from "bmo-ui/app/domain/side-parts";

const props = defineProps<{
  narrow: boolean;
  title: string;
  description?: string;
  // The class that caps the modal's width.
  width: string;
  // Whether the form holds what is not yet kept.
  dirty: boolean;
}>();

const open = defineModel<boolean>("open", { required: true });

const { t } = useI18n();
const guard = useCloseGuard(open, () => props.dirty, t);

// The drawer or modal asking to stand or to close: standing is taken at once, closing asks the guard.
function onOpen(standing: boolean): void {
  if (standing) open.value = true;
  else void guard.leave();
}
</script>
