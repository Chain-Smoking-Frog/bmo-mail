import type { Translate } from "bmo-ui/shared/wording";

// A refusal of the mail service, said in the screen's own words (docs/api.md, 「Refusals」): the service
// answers a kebab-case code and an English sentence for a log, and the screen shows the pack's sentence for
// that code, `mail.error.<code>`. A code the pack holds no sentence for, or a failure that carries no code at
// all, is said by the caller's own words.
export function mailFailure(t: Translate, error: unknown, fallback: string): string {
  return refusalText(t, refusalCode(error), fallback);
}

// The code a failed call was refused with; null where it carries none.
export function refusalCode(error: unknown): string | null {
  const code = (error as { data?: { code?: unknown } } | null)?.data?.code;

  return typeof code === "string" && code !== "" ? code : null;
}

export function refusalText(t: Translate, code: string | null, fallback: string): string {
  if (code === null) return fallback;

  const key = `mail.error.${code}`;
  const said = t(key);

  return said === key ? fallback : said;
}
