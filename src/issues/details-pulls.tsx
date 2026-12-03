// The GitHub pull requests in the details pane (story 4.6). Rust reads them with the details and gives rows ready to draw:
// the title, the state in words, the repository and number, and the page on GitHub. A row is a button: a click, or Return or
// Space with the focus on it, opens the page in the browser.
import { openUrl, Text, View } from "nsh";
import { Button as BaseButton } from "nsh/base";
import type { PullRequestView, PullStateView } from "jira";

import { FocusEnd } from "../ui/focus-end";
import { safeUrl } from "../ui/safe-link";

/** The state's look: a tinted word, so color is never the only sign. The class names are written out for `nsh build`. */
const LOOK: Record<PullStateView, string> = {
  open: "border-success text-success",
  draft: "border-border text-muted-foreground",
  merged: "border-primary text-primary",
  declined: "border-destructive text-destructive",
  unknown: "border-border text-muted-foreground",
};

/** The section's title, or why the pull requests are not shown. */
export function PullsTitle(props: { title: () => string | null; note: () => string | null }) {
  return (
    <View class="gap-1 px-4 pt-2">
      <If when={props.title()}>
        {(title) => <Text testID="details:pulls-title" role="header" accessibilityLevel={2} class="text-[13px] font-medium text-foreground">{title()}</Text>}
      </If>
      <If when={props.note()}>{(note) => <Text testID="details:pulls-note" class="text-xs leading-4 text-muted-foreground">{note()}</Text>}</If>
    </View>
  );
}

/** One pull request. Rust keeps only `https://github.com/` pages; `safeUrl` checks again before it opens. */
export function PullRow(props: { pull: () => PullRequestView }) {
  const open = () => {
    const url = safeUrl(props.pull().url);
    if (url !== null) void openUrl(url).catch(() => {});
  };
  return (
    <View class="px-2">
      <FocusEnd>
        <BaseButton
          testID={`details:pull:${props.pull().url}`}
          role="link"
          accessibilityLabel={props.pull().screenName}
          onPress={open}
          class="flex-row items-start gap-2 rounded-md px-2 py-1.5 hover:bg-accent focus-visible:outline-2 focus-visible:outline-ring"
        >
          <View class={`mt-0.5 rounded border px-1 ${LOOK[props.pull().state]}`}>
            <Text class="text-[11px] font-medium">{props.pull().stateText}</Text>
          </View>
          <View class="min-w-0 flex-1 gap-0.5">
            <Text class="truncate text-[13px] text-foreground">{props.pull().title}</Text>
            <Text class="truncate text-xs text-muted-foreground">
              {props.pull().dateText === null || props.pull().dateText === undefined ? props.pull().placeText : `${props.pull().placeText} · ${props.pull().dateText}`}
            </Text>
          </View>
        </BaseButton>
      </FocusEnd>
    </View>
  );
}
