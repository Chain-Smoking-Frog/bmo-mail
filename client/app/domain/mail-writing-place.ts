import type { Ref } from "vue";

// Where a person was writing in the composer (docs/mail.md, 「Writing」), kept while nothing can be written there. The
// field is known by its name and not its element, since a form drawn anew holds the same fields.

const EDITOR = ".ProseMirror";
// The fields the focus is given back to: the body, the subject, and the address fields by their closed controls.
const FIELDS = `${EDITOR}, input[aria-label], button[aria-haspopup=listbox][aria-label]`;
// The form's empty element that holds the focus meanwhile, and that a question asked meanwhile gives it back to.
const HOLD = "[data-focus-hold]";
// What the form stands in, its header's buttons beside it: the docked panel, the large modal or a phone's drawer.
const COMPOSER = "section, [role=dialog]";
const ELSEWHERE = "input, textarea, select, [contenteditable=true]";

// While `busy`, no key pressed in the composer reaches the page behind as a shortcut, Esc alone let through, which
// closes. Once it ends with the composer still `open`, the focus goes back to the field last written in, or to what
// held it where none was, unless the person has gone to write somewhere else.
export function useWritingPlace(form: Readonly<Ref<{ $el: HTMLElement } | null>>, busy: Ref<boolean>, open: Ref<boolean>) {
  let last: string | null = null;
  let pressed: HTMLElement | null = null;

  const root = () => form.value?.$el;
  const inComposer = (element: Element | null) => (root()?.closest(COMPOSER) ?? root())?.contains(element) === true;

  // Whether the person writes outside every composer, one still on its way out included.
  function writingElsewhere(): boolean {
    const focused = document.activeElement;

    return focused?.matches(ELSEWHERE) === true && !focused.closest(COMPOSER)?.querySelector(HOLD);
  }

  function giveBack(): void {
    drawing.disconnect();

    if (writingElsewhere()) return;

    const drawn = root();
    const field = last === null ? pressed : drawn?.querySelector<HTMLElement>(last);

    if (field) field.focus();
    else if (drawn !== undefined) drawing.observe(drawn, { childList: true, subtree: true });
  }

  // A form drawn anew holds its editor a moment later.
  const drawing = new MutationObserver(() => {
    if (last !== null && root()?.querySelector(last)) giveBack();
  });

  // The focus came to a part of the form. A question that closes hands it to the hold, however late it goes.
  function note(event: FocusEvent): void {
    const target = event.target as HTMLElement;

    if (target.matches(HOLD)) {
      if (!busy.value) giveBack();

      return;
    }

    const field = target.closest(FIELDS);

    if (field !== null) last = field.matches(EDITOR) ? EDITOR : `[aria-label="${CSS.escape(field.getAttribute("aria-label")!)}"]`;
  }

  // The focus put into the body of a draft that took the place of one being written, or the keys still coming would be
  // shortcuts of the page; a person writing somewhere else keeps it.
  function enter(): void {
    last = EDITOR;
    giveBack();
  }

  function onKey(event: KeyboardEvent): void {
    const target = event.target as Element;

    if (event.key !== "Escape" && (target === document.body || inComposer(target))) event.stopPropagation();
  }

  // Before the form is drawn as one nothing can be written in, which would drop the focus.
  watch(
    busy,
    () => {
      if (!busy.value) return;

      const focused = document.activeElement;

      drawing.disconnect();
      window.addEventListener("keydown", onKey, true);

      if (inComposer(focused)) {
        pressed = focused as HTMLElement;
        root()?.querySelector<HTMLElement>(HOLD)?.focus({ preventScroll: true });
      }
    },
    { flush: "sync" },
  );

  watch(
    busy,
    () => {
      if (busy.value) return;

      window.removeEventListener("keydown", onKey, true);

      if (open.value) giveBack();
    },
    { flush: "post" },
  );

  watch(open, () => {
    drawing.disconnect();
    last = null;
    pressed = null;
  });

  onBeforeUnmount(() => {
    drawing.disconnect();
    window.removeEventListener("keydown", onKey, true);
  });

  return { note, enter };
}
