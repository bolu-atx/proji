import { View } from "nsh";

import type { Shortcuts } from "../shortcuts/bind";
import { SetupScreen } from "../setup/setup-screen";
import type { SetupCheck } from "../setup/setup-state";
import { FilterChips } from "./filter-chips";
import type { Issues } from "./issues-state";
import { RowList } from "./row-list";
import { Banner, Empty, Loading, Problem, ReadError, ReadFailed, Syncing } from "./states";
import { NoticeRow, ViewHeader } from "./view-header";

/** The main area: the view's header, then what its state calls for. Saved issues are never
 * hidden by a problem: a problem above them is a banner. With none saved, a setup problem reuses the
 * setup screen. */
export function IssuesMain(props: { issues: Issues; shortcuts: Shortcuts; setup: SetupCheck; again: boolean }) {
  const mode = () => props.issues.mode();
  return (
    <View class="flex-1">
      <ViewHeader issues={props.issues} shortcuts={props.shortcuts} />
      <NoticeRow notice={props.issues.notice} />
      <Banner issues={props.issues} shortcuts={props.shortcuts} setup={props.setup} again={props.again} />
      <FilterChips issues={props.issues} shortcuts={props.shortcuts} />
      <ReadError issues={props.issues} shortcuts={props.shortcuts} />
      <If when={mode() === "list"}>
        <RowList issues={props.issues} onWidth={props.issues.setWidth} />
      </If>
      <If when={mode() === "loading"}>
        <Loading />
      </If>
      <If when={mode() === "syncing"}>
        <Syncing issues={props.issues} />
      </If>
      <If when={mode() === "setup"}>
        <SetupScreen check={props.setup} shortcuts={props.shortcuts} again={props.again} />
      </If>
      <If when={mode() === "error"}>
        <Problem issues={props.issues} shortcuts={props.shortcuts} />
      </If>
      <If when={mode() === "empty"}>
        <Empty issues={props.issues} shortcuts={props.shortcuts} />
      </If>
      <If when={mode() === "failed"}>
        <ReadFailed issues={props.issues} shortcuts={props.shortcuts} />
      </If>
    </View>
  );
}
