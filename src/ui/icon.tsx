import { Image } from "nsh";

import arrowLeft from "../../assets/icons/arrow-left.svg";
import arrowRight from "../../assets/icons/arrow-right.svg";
import copy from "../../assets/icons/copy.svg";
import messageSquare from "../../assets/icons/message-square.svg";
import tag from "../../assets/icons/tag.svg";
import moon from "../../assets/icons/moon.svg";
import sun from "../../assets/icons/sun.svg";
import check from "../../assets/icons/check.svg";
import externalLink from "../../assets/icons/external-link.svg";
import circleDot from "../../assets/icons/circle-dot.svg";
import pullRequest from "../../assets/icons/pull-request.svg";
import circleCheck from "../../assets/icons/circle-check.svg";
import circleMinus from "../../assets/icons/circle-minus.svg";
import circleX from "../../assets/icons/circle-x.svg";
import loaderCircle from "../../assets/icons/loader-circle.svg";
import calendarRange from "../../assets/icons/calendar-range.svg";
import chartGantt from "../../assets/icons/chart-gantt.svg";
import network from "../../assets/icons/network.svg";
import kanban from "../../assets/icons/kanban.svg";
import listChecks from "../../assets/icons/list-checks.svg";
import panelLeft from "../../assets/icons/panel-left.svg";
import chevronsDownUp from "../../assets/icons/chevrons-down-up.svg";
import chevronsUpDown from "../../assets/icons/chevrons-up-down.svg";
import chevronRight from "../../assets/icons/chevron-right.svg";
import arrowUpDown from "../../assets/icons/arrow-up-down.svg";
import list from "../../assets/icons/list.svg";
import listFilter from "../../assets/icons/list-filter.svg";
import slidersHorizontal from "../../assets/icons/sliders-horizontal.svg";
import x from "../../assets/icons/x.svg";
import zoomIn from "../../assets/icons/zoom-in.svg";
import zoomOut from "../../assets/icons/zoom-out.svg";
import calendarX from "../../assets/icons/calendar-x.svg";
import link2 from "../../assets/icons/link-2.svg";
import clock from "../../assets/icons/clock.svg";
import arrowLeftToLine from "../../assets/icons/arrow-left-to-line.svg";
import arrowRightToLine from "../../assets/icons/arrow-right-to-line.svg";
import chevronLeft from "../../assets/icons/chevron-left.svg";
import listTree from "../../assets/icons/list-tree.svg";
import settings from "../../assets/icons/settings.svg";
import user from "../../assets/icons/user.svg";
import refreshCw from "../../assets/icons/refresh-cw.svg";
import circleQuestionMark from "../../assets/icons/circle-question-mark.svg";
import cornerDownRight from "../../assets/icons/corner-down-right.svg";
import octagonX from "../../assets/icons/octagon-x.svg";
import triangleAlert from "../../assets/icons/triangle-exclamation-point.svg";

// Lucide icons (assets/icons/, ISC license). Add an icon here when a screen first uses it. The
// four view icons are for the app rail: the rail test and the later view stories use them.
const ICONS = {
  "panel-left": panelLeft,
  "list-checks": listChecks,
  "calendar-range": calendarRange,
  kanban,
  "chart-gantt": chartGantt,
  network,
  settings,
  // The title bar: the person who is signed in, and the button for light and dark.
  user,
  sun,
  moon,
  // The details pane's buttons. They also use `external-link` and `user`.
  "arrow-left": arrowLeft,
  "arrow-right": arrowRight,
  copy,
  "circle-dot": circleDot,
  // Our own drawing, not Lucide (assets/SOURCES.txt): the pull request markers (story 6.11).
  "pull-request": pullRequest,
  tag,
  "message-square": messageSquare,
  // The setup check: passed, problem, not checked, checking.
  "circle-check": circleCheck,
  "circle-x": circleX,
  "circle-minus": circleMinus,
  "loader-circle": loaderCircle,
  // Onboarding: a checkbox mark, and a link that opens outside the app.
  check,
  "external-link": externalLink,
  // The issue list: the arrow of a parent, the two layouts, sync, a warning.
  "chevron-right": chevronRight,
  "chevrons-down-up": chevronsDownUp,
  "chevrons-up-down": chevronsUpDown,
  list,
  "list-tree": listTree,
  "refresh-cw": refreshCw,
  // Sort and filter (story 4.3): the two header menus, and the remove button of a filter chip.
  "arrow-up-down": arrowUpDown,
  "list-filter": listFilter,
  // Shown fields (story 7.4).
  "sliders-horizontal": slidersHorizontal,
  x,
  "triangle-alert": triangleAlert,
  // The project timeline: zoom, issues without dates, blockers, late, dates outside the range, a narrower column.
  "zoom-in": zoomIn,
  "zoom-out": zoomOut,
  "calendar-x": calendarX,
  "link-2": link2,
  clock,
  "arrow-left-to-line": arrowLeftToLine,
  "arrow-right-to-line": arrowRightToLine,
  "chevron-left": chevronLeft,
  // Blocker markers (story 4.5), three different shapes: blocked, blocking, blocked state unknown. And
  // the mark of a closed parent with blocked issues below it.
  "octagon-x": octagonX,
  "circle-question-mark": circleQuestionMark,
  "corner-down-right": cornerDownRight,
} as const;

/** The name of an icon in `assets/icons/`. */
export type IconName = keyof typeof ICONS;

/** The icon colors. The class names are written out so that `nsh build` can check them. */
const TONES = {
  foreground: "tint-foreground",
  muted: "tint-muted-foreground",
  primary: "tint-primary-foreground",
  /** The primary color itself, on a plain background (a merged pull request). */
  "primary-text": "tint-primary",
  destructive: "tint-destructive",
  success: "tint-success",
  warning: "tint-warning",
} as const;

/** The color token of an icon (default `foreground`). */
export type IconTone = keyof typeof TONES;

/** A Lucide icon, colored with a theme token. It is 16 points, 14 with `small` (rows) or 20 with
 * `large` (the app rail). It is hidden from screen readers: the control around it carries the name. */
export function Icon(props: { name: IconName; tone?: IconTone; small?: boolean; large?: boolean }) {
  return (
    <Image
      src={ICONS[props.name]}
      accessibilityElementsHidden
      class={`${props.large ? "size-5" : props.small ? "size-3.5" : "size-4"} ${TONES[props.tone ?? "foreground"]}`}
    />
  );
}
