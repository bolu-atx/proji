// Links that open an issue in proji: `proji://issue/APP-143`. The app claims the `proji` scheme (`nsh.json` `schemes`), so
// another app (a launcher, a script, a note) can open a saved issue with `open "proji://issue/APP-143"`.
// Anyone can make such a link, so its URL is untrusted input: only an issue key passes, and a link only selects and shows
// an issue, as quick find does. It never changes anything in Jira.

/** The scheme the app claims in `nsh.json`. */
export const LINK_SCHEME = "proji";

const LINK = /^proji:\/\/issue\/([A-Za-z][A-Za-z0-9_]{0,254}-[0-9]{1,18})\/?(?:[?#].*)?$/i;

/** The issue key of a link `proji://issue/<KEY>`, in capitals, or `null` if the link is anything else. */
export function issueKeyOfLink(url: string): string | null {
  if (url.length > 300) return null;
  const match = LINK.exec(url.trim());
  return match === null ? null : match[1]!.toUpperCase();
}

/** The link that opens the issue `key`. */
export const linkOfIssue = (key: string) => `${LINK_SCHEME}://issue/${key}`;
