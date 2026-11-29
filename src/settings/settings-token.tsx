import { Text, View } from "nsh";

import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { CheckboxRow } from "../ui/checkbox-row";
import { Icon } from "../ui/icon";
import { LinkButton } from "../ui/link-button";
import { TextField } from "../ui/text-field";
import { Live, Lines, Section } from "./settings-parts";
import type { Settings } from "./settings-state";

/** Replace the token. The token is typed in a masked field and handed to Rust once. */
export function TokenSection(props: { settings: Settings; shortcuts: Shortcuts }) {
  const s = props.settings;
  const copy = () => s.copy();
  return (
    <Section title="API token" testID="settings-token-section">
      <Text testID="settings-token-source" class="text-[13px] leading-5 text-foreground">{s.view()?.tokenSource ?? ""}</Text>
      <If when={s.tokenBlocked()}>
        {(why) => <Text testID="settings-token-blocked" class="text-[13px] leading-5 text-muted-foreground">{why()}</Text>}
      </If>
      <If when={s.tokenBlocked() === null && s.view() !== null && s.view()?.blocked == null}>
        <View class="gap-3">
          <View class="flex-row flex-wrap gap-x-6 gap-y-2">
            <Each of={copy()?.tokenLinks ?? []} key={(link) => link.url}>
              {(link) => <LinkButton testID={`settings-link-${link().label === copy()?.tokenLinks[0]?.label ? "token" : "help"}`} label={link().label} url={link().url} onPress={() => void s.openLink(link().url)} />}
            </Each>
          </View>
          <Lines testID="settings-token-notes" items={copy() === null ? [] : [copy()?.expiryNote ?? "", copy()?.plainTextWarning ?? ""]} />
          <TextField
            testID="settings-token"
            label="New API token"
            value={s.token()}
            masked
            placeholder={s.tokenResult() === null ? undefined : "••••••••"}
            onChange={s.setToken}
            onSubmit={() => props.shortcuts.run("settings.checkToken")}
            autoFocus={s.place() === "token"}
            help="Paste the new token. It is checked with Jira for this site and this account before it is saved."
          />
          <View class="flex-row items-center gap-2">
            <Button testID="settings-token-check" label="Check token" disabled={!s.canCheckToken()} onPress={() => props.shortcuts.run("settings.checkToken")} />
          </View>
          <Live testID="settings-token-result" text={s.tokenResult()?.text ?? null} />
          <If when={s.tokenResult()?.ok === true}>
            <View class="gap-3">
              <CheckboxRow testID="settings-token-plain" label="I understand that the token is stored as plain text in credentials.json." checked={s.plainOk()} onChange={s.setPlainOk} />
              <View class="flex-row items-center gap-2">
                <Button testID="settings-token-save" label="Save token" variant="primary" disabled={!s.canSaveToken()} onPress={() => props.shortcuts.run("settings.saveToken")} />
              </View>
            </View>
          </If>
        </View>
      </If>
    </Section>
  );
}

/** Disconnect: first what is removed and what stays, then a clear confirmation. The safe button has the focus,
 * so that Return cannot confirm by accident. */
export function DisconnectSection(props: { settings: Settings; shortcuts: Shortcuts }) {
  const s = props.settings;
  const copy = () => s.copy();
  return (
    <Section title="Disconnect" testID="settings-disconnect-section">
      <Text class="text-[13px] leading-5 text-muted-foreground">
        Disconnect removes your token, your settings and the saved issues of this site from this Mac. It never removes anything in Jira.
      </Text>
      <If when={s.view()?.disconnectBlocked}>
        {(why) => <Text testID="settings-disconnect-blocked" class="text-[13px] leading-5 text-muted-foreground">{why()}</Text>}
      </If>
      <If when={s.plan() === null}>
        <View class="flex-row items-center gap-2">
          <Button
            testID="settings-disconnect"
            label="Disconnect…"
            variant="destructive"
            disabled={s.busy() !== null || s.view() === null || s.view()?.disconnectBlocked != null}
            onPress={() => props.shortcuts.run("settings.disconnect")}
          />
        </View>
      </If>
      <If when={s.plan()}>
        {(plan) => (
          <View testID="settings-disconnect-panel" role="alert" accessibilityLabel="Confirm disconnect" class="gap-3 rounded-md border border-destructive/40 bg-destructive/10 p-3">
            <Text role="header" class="text-[13px] font-medium leading-5 text-foreground">What Disconnect does</Text>
            <If when={plan().blocked}>{(why) => <Text testID="settings-plan-blocked" class="text-[13px] leading-5 text-foreground">{why()}</Text>}</If>
            <Text class="text-xs font-medium text-muted-foreground">Removed, in this order</Text>
            <View testID="settings-plan-removes" class="gap-1">
              <Each of={plan().removes.map((line, index) => ({ line, index }))} key={(row) => row.index}>
                {(row) => (
                  <View class="gap-0.5">
                    <Text class="text-[13px] leading-5 text-foreground">{row().line.what}</Text>
                    <If when={row().line.path}>{(path) => <Text class="text-[11px] leading-4 text-muted-foreground">{path()}</Text>}</If>
                  </View>
                )}
              </Each>
            </View>
            <Text class="text-xs font-medium text-muted-foreground">Stays</Text>
            <Lines testID="settings-plan-stays" items={plan().stays.map((line) => line.what)} />
            <If when={copy()}>{(texts) => <LinkButton testID="settings-link-revoke" label={texts().revokeLink.label} url={texts().revokeLink.url} onPress={() => void s.openLink(texts().revokeLink.url)} />}</If>
            <If when={s.outcome()?.plan != null ? s.outcome()?.problem : null}>
              {(changed) => (
                <Text testID="settings-plan-changed" role="alert" class="text-[13px] font-medium leading-5 text-foreground">{`${changed().title}. ${changed().fix}`}</Text>
              )}
            </If>
            <If when={plan().warnings.length > 0}>
              <View testID="settings-disconnect-warnings" role="alert" accessibilityLabel={`Read this before you disconnect. ${plan().warnings.join(" ")}`} class="gap-2 rounded-md border border-border bg-accent p-3">
                <View class="flex-row items-center gap-2">
                  <Icon name="triangle-alert" tone="warning" />
                  <Text role="header" class="text-[13px] font-medium leading-5 text-foreground">Read this before you disconnect</Text>
                </View>
                <Lines testID="settings-plan-warnings" items={plan().warnings} />
              </View>
            </If>
            <View class="flex-row items-center justify-end gap-2">
              <Button
                testID="settings-disconnect-cancel"
                label="Cancel"
                variant="primary"
                disabled={s.busy() === "disconnect"}
                onPress={() => s.cancelPlan()}
                ref={(node) => setTimeout(() => node.focus(), 0)}
              />
              <Button
                testID="settings-disconnect-confirm"
                label="Disconnect and remove"
                variant="destructive"
                disabled={!s.canConfirmDisconnect()}
                onPress={() => props.shortcuts.run("settings.confirmDisconnect")}
              />
            </View>
          </View>
        )}
      </If>
      <If when={s.outcome() !== null && s.outcome()?.done === false && s.outcome()?.plan == null}>
        <View testID="settings-disconnect-result" class="gap-2">
          <Text class="text-[13px] leading-5 text-foreground">{s.outcome()?.text ?? ""}</Text>
          <Lines testID="settings-removed" items={(s.outcome()?.removed ?? []).map((line) => `Removed: ${line.path ?? line.what}`)} />
          <Lines testID="settings-left" items={(s.outcome()?.left ?? []).map((line) => `Left: ${line.path ?? line.what}`)} />
        </View>
      </If>
    </Section>
  );
}

/** The question before leaving with unsaved changes. "Keep editing" has the focus. */
export function DiscardPanel(props: { settings: Settings; shortcuts: Shortcuts }) {
  return (
    <If when={props.settings.discarding() !== null}>
      <View testID="settings-discard-panel" role="alert" accessibilityLabel="Unsaved changes" class="gap-2 rounded-md border border-border bg-accent p-3">
        <Text class="text-[13px] font-medium leading-5 text-foreground">You have changes that are not saved.</Text>
        <Text class="text-[13px] leading-5 text-muted-foreground">If you leave, the changes and a token that you typed or checked are forgotten.</Text>
        <View class="flex-row items-center justify-end gap-2">
          <Button testID="settings-keep" label="Keep editing" variant="primary" onPress={() => props.shortcuts.run("settings.keepEditing")} ref={(node) => setTimeout(() => node.focus(), 0)} />
          <Button testID="settings-discard" label="Discard and leave" variant="destructive" onPress={() => props.shortcuts.run("settings.discard")} />
        </View>
      </View>
    </If>
  );
}
