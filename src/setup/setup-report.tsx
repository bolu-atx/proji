import { Text, View } from "nsh";
import type { Problem, Report } from "jira";

import { ResultRow, SectionTitle } from "./setup-rows";

/** One problem: its title, how to fix it, and the setting or project it is about. All texts are
 * Rust's, and long ones wrap. */
function ProblemItem(props: { problem: Problem }) {
  return (
    <View role="group" class="gap-1 border-t border-border pt-2">
      <Text class="text-[13px] font-medium leading-5 text-foreground">{props.problem.title}</Text>
      <Text class="text-[13px] leading-5 text-foreground">{props.problem.fix}</Text>
      <If when={props.problem.setting}>
        {(setting) => (
          <View class="flex-row gap-2">
            <Text class="w-16 shrink-0 text-xs text-muted-foreground">Setting</Text>
            <Text class="flex-1 text-xs text-foreground">{setting()}</Text>
          </View>
        )}
      </If>
      <If when={props.problem.project}>
        {(project) => (
          <View class="flex-row gap-2">
            <Text class="w-16 shrink-0 text-xs text-muted-foreground">Project</Text>
            <Text class="flex-1 text-xs text-foreground">{project()}</Text>
          </View>
        )}
      </If>
    </View>
  );
}

/** The parts of one result: the settings, the projects, the start date field and the problems. It
 * draws what Rust returned, in Rust's order. It has no account ID: Rust does not send one in the
 * details. */
export function SetupReport(props: { report: () => Report }) {
  return (
    <View testID="setup-report" class="gap-4">
      <If when={props.report().details.length > 0}>
        <View testID="setup-details" role="list" accessibilityLabel="Settings" class="gap-1">
          <Each of={props.report().details} key={(detail) => detail.label}>
            {(detail) => (
              <View class="flex-row gap-2">
                <Text class="w-24 shrink-0 text-xs text-muted-foreground">{detail().label}</Text>
                <Text class="flex-1 text-xs text-foreground">{detail().value}</Text>
              </View>
            )}
          </Each>
        </View>
      </If>
      <If when={props.report().projects.length > 0}>
        <View class="gap-1">
          <SectionTitle text="Projects" />
          <View testID="setup-projects" role="list" accessibilityLabel="Projects">
            <Each of={props.report().projects} key={(project) => project.key}>
              {(project) => (
                <ResultRow
                  testID={`project:${project().key}`}
                  title={project().title}
                  status={project().status}
                  state={project().state}
                />
              )}
            </Each>
          </View>
        </View>
      </If>
      <If when={props.report().startField}>
        {(field) => (
          <View testID="setup-start-field" role="list" accessibilityLabel="Start date field">
            <ResultRow testID="start-field" title={field().title} status={field().status} state={field().state} />
          </View>
        )}
      </If>
      <If when={props.report().problems.length > 0}>
        <View class="gap-2">
          <SectionTitle text="Problems" />
          <View testID="setup-problems" role="list" accessibilityLabel="Problems" class="gap-3">
            <Each of={props.report().problems} key={(problem) => `${problem.code}/${problem.setting ?? ""}/${problem.project ?? ""}`}>
              {(problem) => <ProblemItem problem={problem()} />}
            </Each>
          </View>
        </View>
      </If>
    </View>
  );
}
