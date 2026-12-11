// The Shortcuts tab of Settings (story 6.6): every action with its key and its default key. A row records one key press (with or
// without modifiers) and saves it at once; a key that another action uses names that action and offers to take the key from it.
// The keys live in `src/shortcuts/overrides.ts`, which `bindShortcuts` reads: a change works at once, without a restart.
import { batch, cleanup, computed, signal, Text, untracked, View } from "nsh";

import { inGroupOrder } from "../palette/commands";
import type { Action } from "../shortcuts/action";
import type { Shortcuts } from "../shortcuts/bind";
import { overrides, recording, resetAllKeys, setKeys, tryKey } from "../shortcuts/overrides";
import { keyDescription } from "../shortcuts/labels";
import { Button } from "../ui/button";
import { Kbd } from "../ui/kbd";
import { Live, Section } from "./settings-parts";

/** A key that other actions use, waiting for the person's choice. */
interface Conflict {
  id: string;
  key: string;
  names: string;
  take: Readonly<Record<string, readonly string[]>>;
}

/** The actions a person can give a key: not a dialog's, and not one that runs only in a layer. */
const listed = (actions: readonly Action[]) => inGroupOrder(actions.filter((action) => !action.contexts.includes("dialog") && action.layerOnly !== true), "global");

export function ShortcutsSection(props: { shortcuts: Shortcuts }) {
  const message = signal<string | null>(null);
  const conflict = signal<Conflict | null>(null);
  const rows = computed(() => listed(props.shortcuts.actions()));
  const defaultsOf = new Map(props.shortcuts.defaults.map((action) => [action.id, action.keys]));
  const changed = () => Object.keys(overrides()).length > 0;
  // Leaving the tab ends a recording: no app key would run otherwise.
  cleanup(() => recording.set(null));

  function record(id: string) {
    batch(() => {
      conflict.set(null);
      message.set(null);
      recording.set({ id, onKey: (stroke) => pressed(id, stroke) });
    });
  }

  function pressed(id: string, stroke: string) {
    const label = props.shortcuts.labelOf(id);
    if (stroke === "escape") {
      recording.set(null);
      return;
    }
    const trial = tryKey(props.shortcuts.defaults, id, stroke);
    if (trial.kind === "invalid") {
      message.set(`${keyDescription(stroke)} cannot be used: ${trial.text}.`);
      return; // still recording
    }
    recording.set(null);
    if (trial.kind === "conflict") {
      conflict.set({ id, key: stroke, names: trial.others.map((other) => `“${other.label}”`).join(" and "), take: trial.take });
      return;
    }
    setKeys({ [id]: [stroke] });
    message.set(`“${label}” now uses ${keyDescription(stroke)}.`);
  }

  function replace() {
    const open = untracked(conflict);
    if (open === null) return;
    setKeys({ ...open.take, [open.id]: [open.key] });
    batch(() => {
      conflict.set(null);
      message.set(`“${props.shortcuts.labelOf(open.id)}” now uses ${keyDescription(open.key)}. ${open.names} no longer ${open.names.includes(" and ") ? "use" : "uses"} it.`);
    });
  }

  return (
    <Section title="Shortcuts" testID="settings-shortcuts" first>
      <Text class="text-xs leading-4 text-muted-foreground">
        Choose Record, then press one key, with or without ⌘, ⌃, ⌥ or ⇧. Esc cancels. A change works at once.
      </Text>
      <Live testID="shortcuts-message" text={message()} />
      <If when={conflict()}>
        {(open) => (
          <View testID="shortcuts-conflict" role="group" accessibilityLabel="The key is in use" class="gap-2 rounded-md border border-border p-3">
            <Text class="text-[13px] leading-5 text-foreground">
              {`${keyDescription(open().key)} is used by ${open().names}. Give it to “${props.shortcuts.labelOf(open().id)}” instead?`}
            </Text>
            <View class="flex-row gap-2">
              <Button testID="shortcuts-replace" label="Use it here" variant="primary" onPress={replace} />
              <Button testID="shortcuts-cancel" label="Cancel" onPress={() => conflict.set(null)} />
            </View>
          </View>
        )}
      </If>
      <View class="flex-row">
        <Button testID="shortcuts-reset-all" label="Reset all to defaults" disabled={!changed()} onPress={() => batch(() => {
          resetAllKeys();
          conflict.set(null);
          message.set("Every shortcut uses its default key.");
        })} />
      </View>
      <View testID="shortcuts-list" class="gap-1">
        <Each of={rows()} key={(action) => action.id}>
          {(action) => (
            <ShortcutRow
              action={action()}
              defaults={defaultsOf.get(action().id) ?? []}
              changed={overrides()[action().id] !== undefined}
              refused={props.shortcuts.refused().has(action().id)}
              recording={recording()?.id === action().id}
              onRecord={() => record(action().id)}
              onReset={() => batch(() => {
                setKeys({ [action().id]: null });
                message.set(`“${action().label}” uses its default key again.`);
              })}
            />
          )}
        </Each>
      </View>
    </Section>
  );
}

/** One action: its group and label, its keys (or "None"), its default when it was changed, and its buttons. */
function ShortcutRow(props: {
  action: Action;
  defaults: readonly string[];
  changed: boolean;
  /** A system-wide key (story 6.9) that macOS refused: another app holds it. */
  refused: boolean;
  recording: boolean;
  onRecord: () => void;
  onReset: () => void;
}) {
  const id = () => props.action.id;
  return (
    <View testID={`shortcut:${id()}`} role="group" accessibilityLabel={props.action.label} class="min-h-9 flex-row items-center gap-3 border-b border-border py-1">
      <View class="min-w-0 flex-1">
        <Text class="truncate text-[13px] text-foreground">{props.action.label}</Text>
        <Text class="truncate text-xs text-muted-foreground">
          {[
            props.action.group,
            ...(props.action.systemWide === true ? ["Works from any app"] : []),
            ...(props.changed ? [`Default: ${props.defaults.length === 0 ? "none" : props.defaults.map(keyDescription).join(", ")}`] : []),
          ].join(" · ")}
        </Text>
        <If when={props.refused}>
          <Text testID={`shortcut-refused:${id()}`} class="truncate text-xs text-warning">Another app uses this key. Record another one.</Text>
        </If>
      </View>
      <If
        when={props.recording}
        else={
          <View testID={`shortcut-keys:${id()}`} class="flex-row items-center gap-1">
            <If when={props.action.keys.length > 0} else={<Text class="text-xs text-muted-foreground">None</Text>}>
              <Each of={props.action.keys} key={(key) => key}>
                {(key) => <Kbd keys={key()} />}
              </Each>
            </If>
          </View>
        }
      >
        <View
          testID={`shortcut-recorder:${id()}`}
          role="group"
          accessibilityLabel={`Press the new key for ${props.action.label}. Escape cancels.`}
          accessibilityLiveRegion="polite"
          class="h-7 justify-center rounded-md border border-ring px-2"
        >
          <Text class="text-xs text-foreground">Press a key…</Text>
        </View>
      </If>
      <Button testID={`shortcut-record:${id()}`} label={`Record a key for ${props.action.label}`} text="Record" variant="ghost" disabled={props.recording} onPress={props.onRecord} />
      <Button testID={`shortcut-reset:${id()}`} label={`Reset ${props.action.label} to its default`} text="Reset" variant="ghost" disabled={!props.changed} onPress={props.onReset} />
    </View>
  );
}
