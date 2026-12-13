# Find out why a date is what it is

`explain` walks a date back to what started it. Ask about an activity by its Activity ID:

```sh
totalfloat explain plant.xer A2 --field early_finish
```

```text
A2 early finish 2026-01-13 17:00: its early start and its duration
A2 early start 2026-01-13 09:00: FS with 1h lag on the predecessor calendar from A1 early finish
A1 early finish 2026-01-12 17:00: its early start and its duration
A1 early start 2026-01-12 08:00: data date
```

Read from the top: the finish comes from the start, the start from a link to A1, and so on back to the data date.

`--field` takes `early_start`, `early_finish`, `late_start`, `late_finish` or `total_float`. Total float shows both dates it compares:

```sh
totalfloat explain plant.xer A1 --field total_float
```

Where a calendar gap leaves time that total float doesn't count ([TF-032](../rules/TF-032-float-across-calendar-gaps.md)), `total_float` gives the true value as well, and `check` lists those activities.

With `--level`, or `--level time-limited`, `explain` calculates and levels the projects as `schedule --level` does (with `--project`, only that project is opened), and explains the activity's leveled start and leveled finish ([TF-043](../rules/TF-043-resource-leveling.md), item 18). `--field leveled_start` or `--field leveled_finish` explains one of them. A start leveling delayed names the resource that had no room, the first day it had none, the work using it that day, and the work that handed the resource on to it, whose leveled finish the chain then follows (TF-043, item 27):

```sh
totalfloat explain leveling.xer A2 --level
```

```text
Leveled (resource_limited):
A2 leveled finish 2026-01-12 17:00: its leveled start and its duration
A2 leveled start 2026-01-08 08:00: waited for resource CREW: a minute earlier it had no room on 2026-01-07, used by A1; handed on by A1
A1 leveled finish 2026-01-07 17:00: its leveled start and its duration
A1 leveled start 2026-01-05 08:00: data date
calendar warning: A2 skips 2026-01-10, a day its calendar Synthetic six-day week works and resource CREW's calendar Synthetic workweek doesn't
```

A calendar warning says leveling skipped days the activity's calendar works because a resource's calendar doesn't. In `--json`, the cause of a delayed start has `kind` `resource-limit` with `resource`, `day` and `using`, or `late-start-reached` with `resource` and `day` under time-limited leveling, and `calendar_warnings` lists the warnings.

Explanations come from a fresh calculation, not the stored dates. If `explain` disagrees with a date in the file, that's worth knowing: see [Limitations](limitations.md).
