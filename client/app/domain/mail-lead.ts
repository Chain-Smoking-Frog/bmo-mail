// The place a reply's or a forward's new text stands in, above the signature and the original (docs/mail.md,
// 「Writing」). The service marks it, and a draft change that gives the new text alone looks for the mark, so the
// editor holds it as a block of its own, which a Backspace at its start does not dissolve, rather than dropping an
// element it does not know.

import { Plugin } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import { Node } from "@tiptap/vue-3";

export const LeadPlace = Node.create<{ placeholder: string }>({
  name: "leadPlace",
  group: "block",
  content: "block+",
  defining: true,
  isolating: true,
  addOptions: () => ({ placeholder: "" }),
  parseHTML: () => [{ tag: "div[data-lead]" }],
  renderHTML: () => ["div", { "data-lead": "" }, 0],
  // The editor's own placeholder reaches the outermost lines alone, so an empty line in this block is marked here
  // as the editor marks one there.
  addProseMirrorPlugins() {
    return [
      new Plugin({
        props: {
          decorations: ({ doc, selection }) => {
            const { $anchor } = selection;
            const line = $anchor.parent;

            if (!line.isTextblock || line.content.size > 0 || $anchor.depth < 2 || $anchor.node(-1).type !== this.type) {
              return null;
            }

            const at = $anchor.before();

            return DecorationSet.create(doc, [Decoration.node(at, at + line.nodeSize, { class: "is-empty", "data-placeholder": this.options.placeholder })]);
          },
        },
      }),
    ];
  },
});
