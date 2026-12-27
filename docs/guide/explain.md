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

A chain stops at a link to another project ([TF-030](../rules/TF-030-links-to-other-projects.md), item 10). When that project is in the file, the last step names the activity at the other end as `PROJECT: CODE` and gives the date the link read from it, such as `SYN2: U10 early finish 2027-01-08 17:00: as project SYN2 gives it; the trace ends at the link to another project`. With `--json`, that step's `code` and `date` give the same, and its `field` names the date the link read: `actual_start` or `actual_finish` when the start or finish the link reads has happened, as in `SYN1: A1 actual start 2026-03-02 08:00`. A link to a project that isn't in the file reads the external date stored on the activity, and `explain` gives that date. With `--level`, a link to a project leveled with this one reads that activity's leveled date ([TF-043](../rules/TF-043-resource-leveling.md), item 19), and the step gives it from the leveling, as in `SYN1: A1 leveled finish 2026-01-09 17:00: as project SYN1, leveled with this one, gives it`.

Where a calendar gap leaves time that total float doesn't count ([TF-032](../rules/TF-032-float-across-calendar-gaps.md)), `total_float` gives the true value as well, and `check` lists those activities.

For an unfinished activity on the longest path, `total_float` also gives its critical path drag, such as `Drag 8 working hours on this activity's calendar (TF-046).` With `--json` it's `drag_hours`. When the project can't be calculated without the activity's remaining work, the rest of the explanation is still given, with a line saying why drag isn't ([TF-046](../rules/TF-046-critical-path-drag.md)).

With `--level`, or `--level time-limited`, `explain` calculates and levels the projects as `schedule --level` does (with `--project`, only that project is opened), and explains the activity's leveled start and leveled finish, and its leveled late start and finish ([TF-043](../rules/TF-043-resource-leveling.md), items 18, 23 and 27), and gives its resource-aware float and whether it's on the resource critical path ([Level resources](leveling.md#resource-aware-float-and-the-resource-critical-path)). `--field leveled_start`, `leveled_finish`, `leveled_late_start` or `leveled_late_finish` explains one of them. A start leveling delayed names the resource that had no room, the first day it had none, the work using it that day, and the work that handed the resource on to it, whose leveled finish the chain then follows (TF-043, item 27):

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
Leveled late dates:
A2 leveled late start 2026-01-08 08:00: its leveled late finish and its duration
A2 leveled late finish 2026-01-12 17:00: FS from A3 leveled late start, moved from 2026-01-13 08:00 to working time on calendar 11
A3 leveled late start 2026-01-13 08:00: its leveled late finish and its duration
A3 leveled late finish 2026-01-13 17:00: FS from M1 leveled late start
M1 leveled late start 2026-01-13 17:00: its leveled late finish and its duration
M1 leveled late finish 2026-01-13 17:00: project finish
Resource-aware float 0 hours; on the resource critical path; critical after leveling
```

A calendar warning says leveling skipped days the activity's calendar works because a resource's calendar doesn't. In `--json`, the cause of a delayed start has `kind` `resource-limit` with `resource`, `day`, `using` and `handed_on_by`, or `late-start-reached` with `resource` and `day` under time-limited leveling. A leveled late date's cause can be `resource-link`, with `from` (the successor), `resource` and `lag_hours`, or `float-check-bound`, with `resource`, `day` and `using`. `calendar_warnings` lists the warnings, and `resource_aware_float_hours`, `on_resource_critical_path` and `leveled_critical` describe the activity.

Explanations come from a fresh calculation, not the stored dates. If `explain` disagrees with a date in the file, that's worth knowing: see [Limitations](limitations.md).
