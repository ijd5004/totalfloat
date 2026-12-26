# Level resources

A CPM schedule assumes every resource can do whatever the logic asks of it. When two activities need the same crew at the same time and the crew can't do both, the plan isn't real. Leveling delays work until each resource has room for it, and reports what moved and why.

TotalFloat levels by its own rule, [TF-043](../rules/TF-043-resource-leveling.md). Leveled dates are reported beside the plain CPM dates, which stay as they are.

The examples use the synthetic `fixtures/xer/leveling.xer`, copied here as `leveling.xer`. A crew, CREW, can work 1 unit an hour on a Monday-to-Friday, 8-hour calendar. A1 is in progress on it with 24 hours left. A2 needs the crew for 24 hours at the same time, on a calendar that works Saturdays too. A3 follows A2, and the finish milestone M1 follows A1 and A3.

## Level a schedule

```sh
totalfloat schedule leveling.xer --level
```

```text
Project SYN1 (1)
  data date: 2026-01-05 08:00
  finish: 2026-01-08 17:00 (was 2026-01-08 17:00)
  activities: 4, critical: 3, changed: 0, on dates or float: 0
  leveled (resource_limited): finish 2026-01-13 17:00, plain CPM finish 2026-01-08 17:00
  resource critical path: A1, A2, A3, M1 (1 resource link)
  critical after leveling: 4 activities
  delayed by leveling: 3 activities
    M1 start: 2026-01-08 17:00 to 2026-01-13 17:00
    A2 start: 2026-01-05 08:00 to 2026-01-08 08:00
    A3 start: 2026-01-08 08:00 to 2026-01-13 08:00
  over a limit after leveling: none
  calendar warnings: 1
    A2: from 2026-01-10, skips days CREW's calendar Synthetic workweek doesn't work and its calendar Synthetic six-day week does
Nothing written; pass -o to write a new file
```

The first lines are the plain CPM result, as `schedule` gives it without `--level`. The `leveled` lines follow:

- **The leveled finish** beside the plain CPM finish. Here the crew is busy with A1 until Wednesday night, so A2 waits until Thursday and the finish moves from 8 to 13 January.
- **The resource critical path**, the chain of logic and crew hand-offs that sets the leveled finish, in start order, the first ten, with the count of resource links on it. **Critical after leveling** counts the activities critical by the project's definition, using resource-aware float. Both are explained below.
- **Delayed by leveling** counts the activities whose leveled start or finish is later than their plain CPM one, and lists the first ten.
- **Over a limit after leveling** lists the resources and days still over their limits, with the work on them, the first ten.
- **Calendar warnings** name the activities whose work skips days their own calendar works, because a resource's calendar doesn't, the first ten. `--json` lists every one of each. A2's calendar works Saturdays and the crew's doesn't, so leveling keeps A2's work off Saturday.

Put `--level` after the file name, or write `--level=time-limited`, so the file name isn't read as the mode.

## The ways to level

- **`--level`** (resource-limited) keeps every resource within its limit, however far the finish moves. Work that fits nowhere, even with no other work on its resources, is refused (see below).
- **`--level time-limited`** keeps each activity within its plain CPM float where it can. An activity that has no room by its late start goes at its late start anyway, over the limit, and the report says so. When its predecessors' leveled dates push it past its late start, it goes at the start they give it.

```sh
totalfloat schedule leveling.xer --level time-limited
```

```text
Project SYN1 (1)
  data date: 2026-01-05 08:00
  finish: 2026-01-08 17:00 (was 2026-01-08 17:00)
  activities: 4, critical: 3, changed: 0, on dates or float: 0
  leveled (time_limited): finish 2026-01-08 17:00, plain CPM finish 2026-01-08 17:00
  resource critical path: A2, A3, M1 (0 resource links)
  critical after leveling: 3 activities
  delayed by leveling: 0 activities
  over a limit after leveling: 3 resource-days
    CREW 2026-01-05: 16 units, limit 8; A1 8 (in progress), A2 8 (late start reached)
    CREW 2026-01-06: 16 units, limit 8; A1 8 (in progress), A2 8 (late start reached)
    CREW 2026-01-07: 16 units, limit 8; A1 8 (in progress), A2 8 (late start reached)
Nothing written; pass -o to write a new file
```

A2 is critical, so it has no float to wait in. The finish holds, and the crew is over its limit for three days.

### Smoothing

`--level smoothed` levels as time-limited does, then evens out each resource's day-to-day demand inside float, so a crew isn't idle one day and full the next. It holds each project's finish, and it never puts work over a limit or moves work that time-limited leveling put over one. The rule is [TF-045](../rules/TF-045-resource-smoothing.md).

Smoothing tries each activity that uses a resource at the start of every working day between its predecessors' dates and its successors' dates, up to its plain CPM late start, and keeps the start that makes daily demand most even. Evenness is the sum of each day's demand squared, with each resource measured against its limit so crews of different sizes count alike. It goes over the activities from the latest start back to the earliest, and repeats until nothing moves. The report adds a line such as `smoothing: 3 activities moved in 2 sweeps`, and the JSON report adds `smoothing` with `sweeps`, `moved`, `capped` and `dropped`. Smoothing is dropped, and the time-limited dates stand, when placing the work again from the smoothed starts would move a finish, put a resource over its limit on a new day or further over on a day it already was, put work over a limit that fit before, move work already over a limit, or leave demand less even ([TF-045](../rules/TF-045-resource-smoothing.md), item 9). `explain` says an activity was "moved from its time-limited start … to even out resource …'s demand".

Smoothing gives a steadier crew plan. It doesn't make dates more accurate, and it uses up float: work moved later has less float left.

## What may move

Leveling delays only work that hasn't started: tasks and resource-dependent activities. It never delays these to make room:

- work in progress, and finished work;
- an activity with a mandatory start or finish;
- milestones;
- level of effort and WBS summary activities, whose leveled dates are measured from the work they span.

Work that can't move still follows its predecessors' leveled dates, so a milestone after a delayed activity moves with it.

Leveling places one activity at a time. An activity is ready once all its predecessors are placed. Of the ready ones, work that may not move goes first, so its demand is placed before other work is fitted around it. Then comes the smallest late start from the plain CPM pass, then the smallest total float, then the internal ID. Each activity goes at the earliest working minute, at or after the start its predecessors' leveled dates give it, at which every resource it uses has room for it on every day of its work. An activity's work is never split. In the example, A1 is in progress, so it is placed first, and A2 then finds the crew full until Thursday.

A resource's limit for a day is its maximum units per hour times that day's work hours on the resource's calendar. A resource with no maximum isn't checked. Work runs only on days its own calendar and every assigned resource's calendar both work.

## Read the result

- **Leveled start and finish** are each activity's dates after leveling. The plain CPM dates, float and critical path don't change.
- **Level float** is the plain CPM late finish less the leveled finish, in work hours on the activity's calendar. It's negative when leveling pushed an activity past its late finish. A2's late finish is 7 January at 17:00 and its leveled finish 12 January at 17:00, 32 work hours later on its six-day calendar, so its level float is -32 hours (`level_float_hours` in `--json`).
- **The overload report** lists each resource and day still over its limit after leveling. For each activity on it, it says why it stayed: `in progress`, `mandatory date`, `milestone`, `span`, or under time-limited leveling `late start reached`. Under resource-limited leveling, only work that may not move can leave a day over.

## Resource-aware float and the resource critical path

After leveling, plain float can show slack a crew hand-off has already used up. When the crew passes straight from one activity to the next, the first can't slip without moving the second, though no relationship joins them. TotalFloat records each such hand-off as a **resource link**, a finish-to-start link from the activity that hands the resource on to the one that takes it ([TF-043](../rules/TF-043-resource-leveling.md), items 22 and 24). Resource links are worked out on each run and never written into files.

- **Resource-aware float** is how far an activity can slip from its leveled dates without moving the leveled finish, through its relationships and its resource links (item 23), in work hours on its leveling calendar. TotalFloat also tries each activity at later starts and adds a link, or a bound, where the crew runs out (item 24).
- **Level float** stays beside it: the plain CPM late finish less the leveled finish. The two answer different questions. In the example, A1 has 8 hours of level float, since its plain late finish is Thursday, but no resource-aware float: the crew goes from A1 straight to A2, so A1 can't slip without moving A2.
- **The resource critical path** runs back from the leveled finish through every driving relationship and resource link (item 25). Here it is A1, A2, A3, M1, with the link from A1 to A2. A branch ends at an activity that waited for a limit or a calendar with no hand-off.
- **Critical after leveling** uses the project's definition of critical: resource-aware float at or below the threshold, or on the resource critical path.

Both depend on the leveled schedule TotalFloat produced. Another leveling order would give other links and other float.

`--json` gives `"leveling"` and, for each project, `"leveled"`: every activity's leveled start, leveled finish, level float, leveled late start and finish, resource-aware float (`resource_aware_float_hours`), whether it was delayed, whether it's on the resource critical path and whether it's critical after leveling; the leveled finish; the resource critical path; the resource links, each with its predecessor, successor, resource, day, lag, what found it and whether it drives; the overloads and the calendar warnings ([schedule-1.schema.json](../schemas/schedule-1.schema.json)).

```sh
totalfloat schedule leveling.xer --level --json
```

## Check a leveled result

`explain --level` says why leveling put an activity where it is. A start leveling delayed names the resource that had no room, the first day it had none, the work using it that day, and the work that handed it on, whose dates the chain then follows. Then come the leveled late dates and what set them, through relationships and resource links, and the resource-aware float:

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

For A1, the leveled late finish names the resource link:

```sh
totalfloat explain leveling.xer A1 --level --field leveled_late_finish
```

```text
Leveled (resource_limited):
A1 leveled late finish 2026-01-07 17:00: resource link: it hands resource CREW on to A2, by its leveled late start, moved from 2026-01-08 08:00 to working time on calendar 10
A2 leveled late start 2026-01-08 08:00: its leveled late finish and its duration
A2 leveled late finish 2026-01-12 17:00: FS from A3 leveled late start, moved from 2026-01-13 08:00 to working time on calendar 11
A3 leveled late start 2026-01-13 08:00: its leveled late finish and its duration
A3 leveled late finish 2026-01-13 17:00: FS from M1 leveled late start
M1 leveled late start 2026-01-13 17:00: its leveled late finish and its duration
M1 leveled late finish 2026-01-13 17:00: project finish
Resource-aware float 0 hours; on the resource critical path; critical after leveling
```

`query --usage --level` spreads each resource's remaining units over the leveled dates, so you can see its load week by week:

```sh
totalfloat query leveling.xer --usage CREW
totalfloat query leveling.xer --usage CREW --level
```

```text
CREW Synthetic labor by week, in hours
start           actual   remaining       total       limit
2025-12-29          16           0          16          40
2026-01-05           0          40          40          40
2026-01-12           0           8           8          40
Total 16 actual, 48 remaining over 2 assignments
```

Without `--level`, the week of 5 January holds 48 hours against a limit of 40 and is marked `over`. Leveled, no week is over.

## When a project is refused

Resource-limited leveling refuses a project when an activity fits at no working minute: with no other work on its resources, it still needs more of one in a day than that day's limit. This is usually an assignment whose units per hour are above the resource's maximum. The error names the activity, the resource and the day. In the synthetic `fixtures/xer/usage.xer`, A2 needs its crew at 1.5 units an hour against a limit of 1:

```text
error[leveling-refused]: project 1: leveling can't place activity A2: resource CREW has no room for it on 2026-01-20, even with no other work that day
```

Check the resource's limit and its calendar, or level time-limited, which goes over a limit instead. Leveling also refuses an activity whose calendar and resources' calendars share no working day, and, with `--project`, a project linked to another project in the file that `--project` leaves out; leave out `--project`, or pass `--ignore-external`.

## Several projects

Without `--project`, every project in the file is leveled together, as one network with one pool of resources, so projects sharing a crew compete for it. With `--project`, only that project is opened, and demand from the others isn't counted.

## In the app

In the local app (`totalfloat serve`), the toolbar's leveling picker, or Alt+Shift+L, levels the schedule shown. The grid adds leveled start, leveled finish, level float and resource-aware float columns, the Gantt draws the leveled dates under the plain bars with the resource critical path in magenta and the resource links between them, the inspector's **Leveled** tab says why leveling put the selected activity where it is, and the **Resources** view spreads usage over the leveled dates. See [Leveling](serve.md#leveling).

## Files and agents

A file written with `-o` holds the plain CPM dates, the same as without `--level`. Leveled dates aren't written into files. `--log` records the leveling and what it did: the leveled finish and the counts of delayed activities, resource-days over a limit and calendar warnings ([The scheduling log](schedule.md#the-scheduling-log)).

The MCP `schedule`, `explain` and `usage` tools take `"level": "resource_limited"`, `"time_limited"` or `"smoothed"` ([AI agents](../agents.md)).

What leveling doesn't do yet is listed in [Limitations](limitations.md).
