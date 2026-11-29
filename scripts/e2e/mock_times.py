#!/usr/bin/env python3
"""The times of a mock Jira fixture. Standard library only. `mock_jira.py` imports this file.

- `resolve_now(value, now)` replaces the relative values of a reply before it is sent. `@now` is a
  Jira timestamp, `@now-3h` (minutes, hours or days) moves it. `@date`, `@date+2` and `@date-3` are
  calendar days (`YYYY-MM-DD`), counted on THIS Mac's local calendar: the day the app shows as
  today, not the UTC day.
- `moment(value, now)` is a fixture time as a datetime, for sorting and for the 90-day rule.
- `jira_stamp(at)` is a datetime as Jira writes it.
"""

import re
from datetime import UTC, datetime, timedelta

NOW_FIELD = re.compile(r"^@now(?:([+-])(\d+)([mhd]))?$")
DAY_FIELD = re.compile(r"^@date(?:([+-])(\d+))?$")
STEP = {"m": timedelta(minutes=1), "h": timedelta(hours=1), "d": timedelta(days=1)}


def jira_stamp(at):
    return at.astimezone(UTC).strftime("%Y-%m-%dT%H:%M:%S.000+0000")


def away(now, sign, amount, step):
    delta = step * int(amount)
    return now + delta if sign == "+" else now - delta


def local_day(now, sign, amount):
    """This Mac's local calendar day, `amount` days before or after the day of `now`."""
    day = now.astimezone().date()
    if sign:
        day += timedelta(days=int(amount) if sign == "+" else -int(amount))
    return day.isoformat()


def resolve_now(value, now):
    """Replace `@now`, `@now-3h`, `@date`, `@date+2` and `@date-3` strings in `value`."""
    if isinstance(value, dict):
        return {key: resolve_now(item, now) for key, item in value.items()}
    if isinstance(value, list):
        return [resolve_now(item, now) for item in value]
    if not isinstance(value, str):
        return value
    match = DAY_FIELD.match(value)
    if match:
        return local_day(now, *match.groups())
    match = NOW_FIELD.match(value)
    if not match:
        return value
    sign, amount, unit = match.groups()
    if not sign:
        return jira_stamp(now)
    return jira_stamp(away(now, sign, amount, STEP[unit]))


def moment(value, now):
    """A fixture time as a datetime: `@now-3h` or a Jira stamp."""
    match = NOW_FIELD.match(value)
    if not match:
        return datetime.strptime(value, "%Y-%m-%dT%H:%M:%S.000+0000").replace(tzinfo=UTC)
    sign, amount, unit = match.groups()
    return now if not sign else away(now, sign, amount, STEP[unit])
