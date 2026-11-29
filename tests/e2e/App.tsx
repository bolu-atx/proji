// A test-only app for the end-to-end tests (scripts/e2e/run.sh). It must never ship.
//
// It calls the real `jira` module (`Setup.check()`) and draws what Rust returns. It has no
// logic: every text, code and count comes from Rust. The tests in this folder read what it draws.

import { mount, signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import { Window } from "nsh/desktop";
import { Setup, type Report } from "jira";

function Screen() {
  const report = signal<Report | null>(null);
  const failure = signal<string | null>(null);
  const running = signal(false);

  async function load() {
    try {
      report.set(await Setup.check());
      failure.set(null);
    } catch (error) {
      failure.set(`error: ${error instanceof Error ? error.message : String(error)}`);
    }
  }
  async function check() {
    running.set(true);
    try {
      await load();
    } finally {
      running.set(false);
    }
  }
  void load();

  return (
    <View testID="root" class="flex-1 gap-2 bg-background p-4">
      <Text testID="summary" class="text-sm text-foreground">
        {failure() ?? report()?.summary ?? "Checking..."}
      </Text>
      <Button
        testID="check"
        disabled={running()}
        onPress={check}
        class="self-start rounded-md border border-input bg-secondary px-3 py-1.5 focus-visible:outline-2 focus-visible:outline-ring disabled:opacity-50"
      >
        <Text class="text-xs font-medium text-secondary-foreground">Check again</Text>
      </Button>
      <If when={report()}>
        {(done) => (
          <View class="gap-2">
            <Text class="text-xs text-muted-foreground">{`Site: ${done().site ?? "none"}`}</Text>
            <Text class="text-xs text-muted-foreground">{`Email: ${done().email ?? "none"}`}</Text>
            <Text class="text-xs text-muted-foreground">{`Token source: ${done().tokenSource ?? "none"}`}</Text>
            <If when={done().account}>
              {(account) => (
                <Text class="text-xs text-foreground">{`Account: ${account().accountId} ${account().displayName ?? ""}`}</Text>
              )}
            </If>
            <Each of={done().projects}>
              {(project) => (
                <Text class="text-xs text-foreground">{`Project ${project().key}: ${project().state}${project().name ? ` (${project().name})` : ""}`}</Text>
              )}
            </Each>
            <If when={done().startField}>
              {(field) => (
                <Text class="text-xs text-foreground">{`Start field ${field().id}: ${field().state}${field().name ? ` (${field().name})` : ""}`}</Text>
              )}
            </If>
            <Each of={done().problems}>
              {(problem) => (
                <View class="gap-1 border-t border-border pt-2">
                  <Text class="text-xs font-medium text-foreground">{`Problem ${problem().code}: ${problem().title}`}</Text>
                  <Text class="text-xs text-muted-foreground">{problem().fix}</Text>
                  <Text class="text-xs text-muted-foreground">{`About: ${problem().setting ?? "-"} / ${problem().project ?? "-"}`}</Text>
                </View>
              )}
            </Each>
          </View>
        )}
      </If>
    </View>
  );
}

mount(() => <Window id="main">{() => <Screen />}</Window>);
