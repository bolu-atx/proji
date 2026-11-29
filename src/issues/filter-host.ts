// What the filter menu and the chips need from the view that shows them. The Issues view and the timeline
// both give it, so the menu and its code are the same in both (story 5.2).

import type { ChoiceList, FilterInfo, FilterKind, Filters } from "jira";

/** The view that shows the filter menu. */
export interface FilterHost {
  filter: {
    filterOpen: () => boolean;
    active: () => boolean;
    filters: () => Filters;
    controls: {
      choices(kind: FilterKind, text: string): Promise<ChoiceList>;
      toggle(kind: FilterKind, id: string): void;
      remove(kind: FilterKind, id: string): void;
      setFilterOpen(open: boolean): void;
    };
  };
  /** The types, the chips and the words of the filters that are on, from Rust. */
  filterInfo: () => FilterInfo | undefined;
}
