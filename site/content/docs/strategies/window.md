---
title: Window strategy
description: Serve one variant during a daily time window in a chosen time zone and another outside it, optionally only on some weekdays.
---

The window strategy is for a daily on/off window: "on from 08:00 to 20:00 in Kolkata, off the rest of the day". It needs neither `subject_id` nor `attempt`, so everyone gets the same answer at any moment. The reason is `window` inside the window and `window_off` outside it.

```json
{
  "strategy": {
    "type": "window",
    "variant": "true",
    "default": "false",
    "from": "08:00",
    "to": "20:00",
    "timezone": "Asia/Kolkata"
  }
}
```

## Behaviour

- The server converts the current time into `timezone` and compares its wall-clock time with `from` and `to`. Daylight saving changes move the window with the local clock.
- `from` is inclusive and `to` is exclusive: at 08:00 the window is on, and at 20:00 it is already off.
- If `from` is after `to`, the window wraps midnight. `"from": "22:00", "to": "06:00"` is on from 22:00 until 06:00 the next morning.
- `days` limits the window to weekdays. Empty or omitted means every day. For a window that wraps midnight, the day it starts on is the one that counts: with `["Fri"]`, 01:00 on Saturday is still inside Friday's window.

## Fields

| Field | Rules |
|---|---|
| `variant` | A variant key on the flag. Served inside the window. |
| `default` | A variant key on the flag. Served outside the window. |
| `from`, `to` | 24-hour `HH:MM` or `HH:MM:SS`. They must differ. |
| `timezone` | An IANA time zone name such as `UTC`, `Europe/London` or `Asia/Kolkata`. Defaults to `UTC`. |
| `days` | Optional list of `Mon`, `Tue`, `Wed`, `Thu`, `Fri`, `Sat`, `Sun`. |

Times that are not valid, such as `25:00`, fail while the request body is parsed and get `422`. Other problems are reported as `400` with a message such as `window: unknown variant 'x'`, `window: unknown timezone 'x'` or `window: from and to must differ`. See [errors](/docs/errors/#400-bad-request).

## Examples

Business hours in London, weekdays only:

```json
{ "strategy": { "type": "window", "variant": "true", "default": "false",
  "from": "09:00", "to": "17:30", "timezone": "Europe/London",
  "days": ["Mon", "Tue", "Wed", "Thu", "Fri"] } }
```

Overnight, in UTC: on from 22:00 until 06:00.

```json
{ "strategy": { "type": "window", "variant": "true", "default": "false",
  "from": "22:00", "to": "06:00", "timezone": "UTC" } }
```

## Interactions

- The [kill switch](/docs/flags/#enabled-and-the-kill-switch) and [overrides](/docs/flags/#overrides) are checked first and win over the window.
- [Promotion](/docs/promotion/) copies the window as it is. The time zone travels with it, so a promoted window keeps its local meaning in the target environment.
- Use [scheduled](/docs/strategies/scheduled/) for changes at specific dates and times. A window repeats every day.

More examples are in [recipes](/docs/recipes/#business-hours-window). See also the [strategies overview](/docs/strategies/).
