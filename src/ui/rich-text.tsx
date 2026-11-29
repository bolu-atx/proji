import { openUrl } from "nsh";
import { TextView } from "nsh/base";

import { safeUrl } from "./safe-link";

/** The Markdown options of every Jira text. Jira text is untrusted, and `ext/jira/src/adf.rs` says
 * which `TextView` options its output needs (names from `nsh-base-0.7.2/src/text_view/extension.rs`):
 * `html`, `math`, `alerts` and `images` OFF (they are on by default), `frontmatter`, `mdx` and `streaming`
 * left off, `links` on for link marks. */
export const RICH_TEXT_OPTIONS = {
  html: false,
  math: false,
  alerts: false,
  images: false,
  links: true,
  frontmatter: false,
  mdx: false,
  streaming: false,
} as const;

/** Shows Markdown that Rust made from Jira text. THE ONE WAY to show Jira text: no other file imports
 * `TextView`, so no text can show without `RICH_TEXT_OPTIONS`.
 *
 * Links: `links="report"` is `TextView`'s default and is set here on purpose: a press is only
 * reported, and the view opens nothing (`nsh-base` `text_view/view.rs` `link_press` is the only place
 * in `TextView` that calls `open_url`, and only for `links="open"`). `onLinkPress` opens an address
 * through the app's `openUrl`, and only if `safeUrl` accepts it (http or https). An anchor (`#...`) or
 * any other address is dropped. There is no `renderCustom`, `renderImage`, `onImagePress` or code block
 * action, so nothing else can open anything. The text can be selected. */
export function RichText(props: { markdown: string; testID?: string }) {
  return (
    <TextView
      testID={props.testID}
      markdown={props.markdown}
      options={RICH_TEXT_OPTIONS}
      links="report"
      selectable
      class="text-[13px] leading-5 text-foreground"
      classes={{ heading: "font-semibold", heading1: "text-base", heading2: "text-[15px]", heading3: "text-sm" }}
      onLinkPress={(event) => {
        const url = safeUrl(event.url);
        if (url !== null) void openUrl(url).catch(() => {});
      }}
    />
  );
}
