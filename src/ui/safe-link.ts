/** The address of a link that may be opened: an absolute `http` or `https` address with a host, and
 * nothing else. It is the last gate before `openUrl`. Rust's converter (`adf.rs`) already makes links only
 * for such addresses, so this only guards against a mistake there. Not allowed: other schemes
 * (`javascript:`, `file:`, `mailto:`, `data:`), a link with no host, a user name or password in the
 * address (`https://trusted@evil`), a backslash, and spaces or control characters. Returns the address
 * as it was, or `null`. */
export function safeUrl(url: string): string | null {
  if (url.length === 0 || url.length > 4096) return null;
  for (let at = 0; at < url.length; at++) {
    const code = url.charCodeAt(at);
    // Space and control characters, DEL and the C1 controls, the line and paragraph separators, backslash.
    if (code <= 0x20 || (code >= 0x7f && code <= 0x9f) || code === 0x2028 || code === 0x2029 || code === 0x5c) return null;
  }
  const match = /^https?:\/\/([^/?#@]+)(?:[/?#].*)?$/i.exec(url);
  return match === null || match[1] === undefined || match[1] === "" ? null : url;
}
