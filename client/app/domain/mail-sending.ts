import { useIsland } from "bmo-ui/app/domain/island";

import { mailApi } from "./mail-api";
import { refusalCode, refusalText } from "./mail-refusals";

import type { Draft, MailSend } from "../../shared/mail";

// How long after its time a send is asked after, and again while it is still on its way.
const ASK_AFTER_MS = 2_000;

// The refusals a send met as it went that the composer lets a person settle.
const SETTLED_IN_COMPOSER = ["missing-pictures", "draft-changed"];

// A send on its way (docs/mail.md, 「Writing」): the undo button that takes it back while it waits, and what
// became of it once it has gone. `reopen` puts the draft it is given to read back in the composer and answers whether
// it did, since a composer that stays open leaves no place for it; `settled` is told the account whose send has had
// its time.
export function useMailSending(reopen: (read: () => Promise<Draft>) => Promise<boolean> | undefined, settled: (account: string) => void) {
  const { t } = useI18n();
  const island = useIsland(t);

  // The undo-send button stands for as long as the send waits; taking it back reopens the draft.
  function onSent(account: string, send: MailSend): void {
    const sender = mailApi(account);
    const waiting = Math.max(0, send.sendAt - Date.now());
    let cancelled = false;

    async function openDraft(): Promise<void> {
      try {
        if (!(await reopen(() => sender.openDraft(send.draftId)))) island.say({ title: t("mail.message.draft_not_opened") });
      } catch (error) {
        island.fail(error, t("mail.error.draft_open_failed"));
      }
    }

    island.say({
      title: t("mail.status.sending"),
      duration: waiting,
      actions: [
        {
          label: t("mail.action.cancel_send"),
          press: async () => {
            try {
              await sender.cancelSend(send.id);
              cancelled = true;
            } catch (error) {
              if (refusalCode(error) === "conflict") {
                island.say({ title: t("mail.status.already_sent") });

                return;
              }

              island.fail(error, t("mail.error.cancel_send_failed"));

              return;
            }

            await openDraft();
          }
        }
      ]
    });

    // A failure the composer settles stands until it is pressed, and leads there.
    function sayFailed(code: string | null): void {
      const settles = code !== null && SETTLED_IN_COMPOSER.includes(code);

      island.say({
        title: t("mail.error.send_failed"),
        description: t("mail.message.kept_in_drafts", { reason: refusalText(t, code, t("mail.error.failed")) }),
        tone: "error",
        ...(settles
          ? {
              duration: null,
              actions: [
                {
                  label: t("mail.action.open_draft"),
                  press: openDraft
                }
              ]
            }
          : {})
      });
    }

    async function follow(): Promise<void> {
      if (cancelled) return;

      try {
        const now = await sender.sendState(send.id);

        if (now.state === "waiting") {
          setTimeout(() => void follow(), ASK_AFTER_MS);

          return;
        }

        if (now.state === "failed") {
          sayFailed(now.failureCode ?? null);
        } else if (now.state === "sent") {
          island.say({ title: t("mail.message.sent"), tone: "success" });
        }
      } catch {
        // The send's state could not be read; the Sent and Drafts folders say where the message is.
      }

      settled(account);
    }

    setTimeout(() => void follow(), waiting + ASK_AFTER_MS);
  }

  return { onSent };
}
