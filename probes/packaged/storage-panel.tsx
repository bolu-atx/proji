import { signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { Probe } from "probe";
import { Line, ProbeButton, Section } from "./controls";

/** The bundle of the TSX side. Change it, then package again. */
export const TSX_BUILD = "tsx-build-1";

function describe(error: unknown): string {
  return `error: ${error instanceof Error ? error.message : String(error)}`;
}

/** Folders, one SQLite value and the fake keychain token. TSX only shows
 * results. Rust owns the folders, the database and the token. */
export function StoragePanel(props: { onFocus: () => void }) {
  const folders = signal("checking...");
  const foldersOk = signal(false);
  const value = signal("hello");
  const valueResult = signal("not run");
  const tokenResult = signal("not run");

  Probe.folders().then(
    (result) => {
      folders.set(`data ${result.dataDir}, config ${result.configDir}`);
      foldersOk.set(true);
    },
    (error) => folders.set(describe(error)),
  );

  async function run(target: { set: (text: string) => void }, task: () => Promise<string>) {
    target.set("working...");
    try {
      target.set(await task());
    } catch (error) {
      target.set(describe(error));
    }
  }

  return (
    <View>
      <Section title="Build">
        <View>
          <Line label="TSX" testID="build-tsx" value={() => TSX_BUILD} />
          <Line label="Rust" testID="build-rust" value={() => Probe.build()} />
        </View>
      </Section>
      <Section title="Folders (PROJI_DATA_DIR and PROJI_CONFIG_DIR)">
        <Line label="Status" testID="folders-status" value={() => folders()} />
      </Section>
      <Section title="SQLite value">
        <View class="gap-2">
          <Input
            testID="value-input"
            value={value()}
            onChange={(e) => value.set(e.value)}
            onFocus={props.onFocus}
            placeholder="A value to save"
            class="rounded-md border border-input bg-background px-2 py-1 text-xs text-foreground focus-visible:outline-2 focus-visible:outline-ring"
          />
          <View class="flex-row gap-2">
            <ProbeButton
              testID="save-value"
              label="Save value"
              disabled={!foldersOk()}
              onFocus={props.onFocus}
              onPress={() =>
                run(valueResult, async () => {
                  await Probe.saveValue(value());
                  return "saved";
                })
              }
            />
            <ProbeButton
              testID="read-value"
              label="Read value"
              disabled={!foldersOk()}
              onFocus={props.onFocus}
              onPress={() =>
                run(valueResult, async () => {
                  const saved = await Probe.readValue();
                  return saved === null ? "missing" : `read: ${saved}`;
                })
              }
            />
          </View>
          <Line label="Result" testID="value-result" value={() => valueResult()} />
        </View>
      </Section>
      <Section title="Keychain (fake token, service com.boluatx.proji.probe.packaged)">
        <View class="gap-2">
          <View class="flex-row gap-2">
            <ProbeButton
              testID="save-token"
              label="Save token"
              disabled={!foldersOk()}
              onFocus={props.onFocus}
              onPress={() =>
                run(tokenResult, async () => {
                  await Probe.saveToken();
                  return "saved";
                })
              }
            />
            <ProbeButton
              testID="check-token"
              label="Check token"
              disabled={!foldersOk()}
              onFocus={props.onFocus}
              onPress={() =>
                run(tokenResult, async () => {
                  const state = await Probe.checkToken();
                  return state === "matches" ? "found and matches" : state === "missing" ? "missing" : "found but different";
                })
              }
            />
            <ProbeButton
              testID="clean-token"
              label="Clean up token"
              disabled={!foldersOk()}
              onFocus={props.onFocus}
              onPress={() =>
                run(tokenResult, async () => ((await Probe.cleanToken()) ? "cleaned up" : "nothing to clean up"))
              }
            />
          </View>
          <Line label="Result" testID="token-result" value={() => tokenResult()} />
          <Text class="text-xs text-muted-foreground">The UI never shows the token.</Text>
        </View>
      </Section>
    </View>
  );
}
