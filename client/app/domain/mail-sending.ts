import { useIsland } from "bmo-ui/app/domain/island";

import { mailApi } from "./mail-api";

import type { Draft, MailSend } from "../../shared/mail";

// A send on its way (docs/mail.md, 「Writing」): the undo button that takes it back while it waits, and what
// became of it once it has gone. `reopen` puts a draft back in the composer; `settled` is told the account
// whose send has had its time.
export function useMailSending(reopen: (draft: Draft) => Promise<void> | undefined, settled: (account: string) => void) {
  const { t } = useI18n();
  const island = useIsland(t);

  // The undo-send button stands for as long as the send waits; taking it back reopens the draft.
  function onSent(account: string, send: MailSend): void {
    const sender = mailApi(account);
    const waiting = Math.max(0, send.sendAt - Date.now());
    let cancelled = false;

    island.say({
      title: t("mail.status.sending"),
      duration: waiting,
      actions: [
        {
          label: t("mail.action.cancel_send"),
          press: async () => {
            cancelled = true;

            try {
              await sender.cancelSend(send.id);
              await reopen(await sender.openDraft(send.draftId));
            } catch (error) {
              if ((error as { data?: { code?: unknown } } | null)?.data?.code === "conflict") {
                island.say({ title: t("mail.status.already_sent") });

                return;
              }

              island.fail(error, t("mail.error.cancel_send_failed"));
            }
          }
        }
      ]
    });

    setTimeout(async () => {
      if (cancelled) return;

      try {
        const now = await sender.sendState(send.id);

        if (now.state === "failed") {
          island.say({ title: t("mail.error.send_failed"), description: t("mail.message.kept_in_drafts", { reason: now.failure ?? "" }), tone: "error" });
        } else if (now.state === "sent") {
          island.say({ title: t("mail.message.sent"), tone: "success" });
        }
      } catch {
        // The send's state could not be read; the Sent and Drafts folders say where the message is.
      }

      settled(account);
    }, waiting + 2_000);
  }

  return { onSent };
}
