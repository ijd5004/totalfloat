# TF-043: Resource leveling

How leveling delays work so each resource stays within its limit, and what it reports.

## Statement

1. **When it runs.** Leveling runs only when the `leveling` option asks for it. The plain CPM calculation runs first, by TF-014 to TF-032, and leveling changes none of its dates, float, critical flags or longest path. Leveled dates sit beside them.
2. **What may move.** Leveling may delay a task-dependent or resource-dependent activity that hasn't started. It never delays these to make room on a resource:
   - work in progress, and finished work;
   - an activity whose primary constraint is a mandatory start or a mandatory finish;
   - milestones;
   - level-of-effort and WBS summary activities.
3. **Work that may not move.** Work in progress, finished work, activities with a mandatory date and milestones get the leveled dates the forward-pass rules give them from their predecessors' leveled dates (TF-014 to TF-025, TF-030). A mandatory date holds as TF-016, item 3, and TF-005 set out. A milestone, or work in progress under retained logic (TF-022), follows a delayed predecessor through its links.
4. **Spans.** Level-of-effort and WBS summary activities aren't placed. Once every other activity is placed, their leveled dates are measured from the leveled dates of the work they span, by TF-027's forward-pass items.
5. **Ready.** Leveling places activities one at a time. An activity is ready once every predecessor is placed. Links into or out of a level-of-effort or WBS summary activity take no part, as in the plain passes (TF-027, item 1). An activity that hasn't started and whose primary constraint is a mandatory date is ready from the start, since links into it don't move it (TF-016, item 3; TF-005, item 1).
6. **Order.** The next activity placed is the ready one that comes first by:
   1. work leveling may not move, before work it may;
   2. the smallest remaining late start from the plain CPM pass, as a moment on the clock;
   3. the smallest total float from the plain CPM pass, in minutes;
   4. the lowest activity ID, the internal ID TF-014 orders ready work by.

   These values come from the plain CPM pass, once, before leveling starts.
7. **Earliest start.** An activity's earliest start is the start the forward-pass rules give it from its predecessors' leveled dates: the anchor, each relationship with its lag on its lag calendar, and forward-pass constraints. An as-late-as-possible activity starts no earlier than the start TF-017 gives it in the plain CPM pass. Work that may not move goes at its earliest start.
8. **Candidate starts.** The candidates for an activity leveling may move are its earliest start and each later moment when room on one of its resources can grow: a placed activity's use of the resource ends, the resource's limit rises, or a day begins. Each moment is read at the next working time on the activity's calendar. The activity goes at the first candidate where it fits (item 12), with the limits of items 13 and 14.
9. **No splitting.** Leveling changes neither an activity's calendar nor its duration, which is the remaining duration the plain CPM pass used, an honored expected finish included (TF-018, item 1). A delayed activity's finish moves with its start. Its leveled finish is its leveled start plus its duration on its calendar (TF-013), so its work pauses only for nonworking time on that calendar.
10. **A day's limit.** A day runs from midnight to midnight. A resource's limit for a day is its maximum units per hour in force (TF-001) times the work hours that day on the resource's calendar, or, for a resource with none, on the default calendar of the lowest-ID opened project that holds the resource. A rate that takes effect during the day limits the rest of that day. A resource with no maximum in force has no limit and isn't checked.
11. **A day's demand.** An activity's demand on a resource for a day is the remaining units of its assignments to that resource that fall in the day, spread over the activity's leveled dates by each assignment's curve or typed spread, on the calendar its work runs on (TF-039, TF-040, TF-028). Assignments that name a role and no resource aren't checked, and neither are role limits.
12. **Fitting.** An activity fits at a start when, on every day of its work from that start, every resource it uses has room for it: the demand already placed on the resource that day plus the activity's own is at most the day's limit, each rounded to hundredths. Every resource on the activity is checked together.
13. **`resource_limited`.** An activity leveling may move goes at its first candidate that fits, however late. The candidates end after seven days of day starts past the latest of its earliest start and every moment that can change its room: the end of each placed activity's use of its resources, each change in their limits, and each calendar exception on its calendar and its resources' calendars. An activity that fits at none of them refuses the project, and the error names the activity, and a resource and a day it doesn't fit on at its last candidate. By then only its own demand is on its resources, as when it works on a day its resource's calendar doesn't.
14. **`time_limited`.** An activity's candidates stop at its remaining late start from the plain CPM pass. An activity that fits at none of them goes at that late start, or at its earliest start when that is later, over the limit.
15. **The profile.** Each placed activity's demand is added to the demand already placed, whether or not it fit. Spans add none during placement.
16. **The overload report.** After leveling, each resource's demand from all work, spans included, is checked day by day against its limit, as in item 12. The report lists each resource and day over its limit, with the demand and the limit, and each activity using the resource that day. For each one leveling may not move, it says why: in progress, a mandatory date, a milestone or a span. Under `time_limited` it marks each activity that fit at no candidate and went over the limit. The report runs in resource ID order, then by day, then by activity ID.
17. **Leveled dates and level float.** Each activity gets a leveled start and a leveled finish. Its level float is its late finish from the plain CPM pass less its leveled finish, in work time on its calendar, whatever float type the project uses for total float (TF-015). Level float is negative when leveling pushed the activity past its late finish. A project's leveled finish is the latest leveled finish of its activities.
18. **What set a leveled date.** A leveled start at the activity's earliest start records that start's own cause, as the forward pass records it (TF-014, item 11). A later leveled start records the resource: at the last candidate tried before the one it took, the first day of its work with no room on one of its resources, that resource, and the activities using it that day, in ID order. Where several of its resources had no room that day, the lowest resource ID is recorded. Under `time_limited`, an activity that fit at no candidate and went over the limit records that, with the first day and lowest resource ID over the limit at its start. A leveled finish records its duration from the leveled start.
19. **Projects opened together.** The projects opened together (TF-031) are leveled as one network with one pool of resources, once, after the plain CPM rounds settle. Links between them are ordinary links for items 5 to 8, and item 6's order runs across all of them. Each activity keeps its own project's data date. Demand from projects that aren't opened isn't counted.
20. **Files.** Leveled dates aren't written into files. A file written after leveling holds the plain CPM dates.
21. **Scope.** The leveled dates are TotalFloat's own, from this rule. They don't aim to match the leveled dates another scheduler stores in a file.

## Options

- **`leveling`**: `off` (default), `resource_limited` or `time_limited`. It is set on the command, and no file setting selects it. Without it, `off` applies, because leveling changes dates for reasons outside the network, so it runs when a user asks for it.

## Sources

- `standard`: [PMI Practice Standard for Scheduling](sources.md#pmi-scheduling-2011), §3.4.3, p. 36: level of effort is excluded from leveling. Items 2 and 4.
- `standard`: [PMI Practice Standard for Scheduling](sources.md#pmi-scheduling-2011), §3.2.6, pp. 31–32: choose leveling settings, weigh duration against capacity, review allocations across all work, and avoid changing logic or constraints only to force a leveling result. Items 2, 13, 14 and 16.
- `standard`: [PMI Practice Standard for Scheduling](sources.md#pmi-scheduling-2011), chapter 4, p. 51, and glossary, pp. 129–130: resource-leveled dates are distinct dates, and resource-limited float is measured against the CPM late finish. Items 1 and 17.
- `standard`: [GAO Schedule Assessment Guide](sources.md#gao-sag), "Summary Logic", pp. 34–35: summary activities take their dates from lower-level work. Items 2 and 4.
- `standard`: [GAO Schedule Assessment Guide](sources.md#gao-sag), Best Practice 3, pp. 57–61: leveling adjusts starts to availability, the finish may slip once float is used up, and delays from critical resources are documented. Items 13 and 16.
- `standard`: [GAO Schedule Assessment Guide](sources.md#gao-sag), Best Practice 6, pp. 77, 86–87: resource delays can break the logic-only critical path, and the resource-driven sequence needs analysis. Items 1 and 18.
- `standard`: [Kolisch](sources.md#kolisch-1996), §3.1, pp. 3–4: the serial scheme places one activity at a time from those whose predecessors are placed, at the earliest position where every resource it needs has room, and breaks equal priorities by the smallest label. Items 5, 6, 8 and 12.
- `standard`: [Kolisch](sources.md#kolisch-1996), §2: every required resource is checked together. Item 12.
- `standard`: [Kolisch](sources.md#kolisch-1996), §5.1, Table 1, and §5.2: latest start led the priority rules compared. Item 6.
- `standard`: [Kim](sources.md#kim-2003), §3.2.2, pp. 31–32: a complete serial order, ending with smaller late start, total float and ID. Item 6.
- `standard`: [Kolisch and Hartmann 1999](sources.md#kolisch-hartmann-1999), §7.3.1: priority values can be static, computed once, or recomputed as the schedule grows. Item 6.
- `standard`: [Sprecher, Kolisch and Drexl](sources.md#sprecher-kolisch-drexl-1995), §§3–4: the schedule classes the serial scheme produces in the basic model. Item 8.
- `standard`: [Hartmann and Briskorn](sources.md#hartmann-briskorn-2010), §2.1, p. 3: the base problem forbids interruption, and calendar-only breaks are a variant of their own. Item 9.
- `standard`: [Hartmann and Briskorn](sources.md#hartmann-briskorn-2010), §4.6, p. 11: capacity that varies with time. Item 10.
- `standard`: [Hartmann and Briskorn](sources.md#hartmann-briskorn-2010), §§6.1–6.2, pp. 16–17: project networks combined under one pool of resources. Item 19.
- `standard`: [AACE 10S-90](sources.md#aace-10s-90), RESOURCE LIMITED SCHEDULING and TIME-LIMITED SCHEDULING: resource-limited scheduling honors capacities, and time-limited scheduling can exceed them once an activity reaches its late start. Items 13 and 14.
- `standard`: [AACE 10S-90](sources.md#aace-10s-90), LEVEL START/SCHEDULE, LEVEL FINISH/SCHEDULE, LEVEL FLOAT and SPLITTING: leveled dates have their own names, level float compares the leveled finish with the late finish, and splitting interrupts an activity. Items 9 and 17.
- `standard`: [NASA Schedule Management Handbook](sources.md#nasa-smh), Rev. 2, pp. 105, 107, 126–130: resource quantities and calendars, and how resource calendars interact with task calendars. Items 10 and 11.
- `standard`: [NASA Schedule Management Handbook](sources.md#nasa-smh), Rev. 2, pp. 131–134: leveling results need review, and automated leveling can hide delays. Items 16 and 18.
- `standard`: [NDIA PASEG](sources.md#ndia-paseg), §§5.10, 6.2, pp. 71, 81–84: resource calendars can express quantities that change over time, and tools time-phase resources against a task or resource calendar. Items 10 and 11.
- `standard`: [Hartmann and Kolisch](sources.md#hartmann-kolisch-2000), §3, and [Kolisch and Hartmann 2006](sources.md#kolisch-hartmann-2006), §3: published comparisons depend on the instances and the search budget. Items 8 and 21.
- `own-choice`: items 1 and the option's default, 2 and 3 apart from level of effort, 4, 5 (span links), 6.1, 7, 8 (day starts and limit changes), 9 (the duration kept), 10 to 12 (days, calendars and roles), 13 (the refusal and where the candidates end), 15, 16, 18 (one recorded resource), 19 (once, after the rounds), 20 and 21; the reasoning is under Rationale.

## Rationale

The rule follows Kolisch's serial scheme (Kolisch, §3.1) with a latest-start priority. The maintainer accepted the decisions it writes up on [#64](https://github.com/ijd5004/totalfloat/issues/64); the survey, [resource-leveling-literature.md](resource-leveling-literature.md), records the alternatives.

**What may move.** Only level of effort's exclusion has a published source (PMI, §3.4.3). The rest are own choices. Work in progress has started, and delaying its remaining work would interrupt it, which item 9 excludes. A mandatory date is one the planner fixed, and TF-016 already lets it override logic; PMI §3.2.6 advises against changing constraints only to force a leveling result. A WBS summary takes its dates from the work below it (GAO, pp. 34–35). A milestone takes no resources (TF-038, item 11), so delaying one frees nothing. Work that may not move still follows logic (item 3), because a leveled schedule that broke a link would be wrong in a way the plain CPM result isn't.

**Spans.** A span's dates depend on the leveled dates of the work it spans, so they are known only after placement (item 4). Their demand is left out of placement for the same reason and counted in the overload report (items 15 and 16).

**Order.** Latest start led Kolisch's comparison (§5.1, Table 1). Kim gives a complete order of smaller late start, shorter duration, smaller total float and smaller ID (§3.2.2); the accepted order leaves out the duration key. The lowest internal ID ends every tie, as TF-014 does for ready work. Work that may not move comes first (item 6.1) so that its demand is placed before movable work is fitted around it. Placed later, its demand could land on capacity a movable activity had already taken, and leave an overload leveling could have avoided. Kolisch's basic model has only zero-lag finish-to-start links, where late-start order already respects logic. TotalFloat's links include the other three types and negative lags, so the ready set (item 5) enforces logic directly. An activity with a mandatory date is ready from the start because links into it don't move it.

**Earliest start.** The forward-pass rules apply to leveled dates unchanged, so leveling uses the same date rules and adds a resource check (item 7). An as-late-as-possible activity keeps its plain CPM start as a lower bound, so leveling never pulls it earlier than the planner asked. Leveling keeps the plain CPM duration (item 9), so a delayed activity keeps its length and its demand; recalculating an expected finish after a delay would shorten it to fit.

**Candidate starts.** Kolisch's candidates are the finishes of placed activities. Calendars and limits that change over time add moments when room can appear (survey, §3), so day starts and limit changes are candidates too (item 8). The candidates are a set the rule defines. A start between two of them can fit where neither does, and the rule takes the first candidate that fits. The search ends a week of day starts after nothing more can change, since a week covers every day of a repeating work week (item 13). Leveling makes one pass with no improvement passes. Every leveled date then has one cause that `explain` can name, and the cost grows with the activities and their candidates. The published comparisons rank methods with many passes higher (Kolisch and Hartmann 2006, §3), and an improvement pass could come later as another option. Sprecher, Kolisch and Drexl show that the serial scheme gives an active schedule in the basic model; this rule claims no such property for TotalFloat's network, with its calendars, lags and progress.

**Days.** Limits are given per hour, and `query --usage` already turns them into a limit per period, with days the shortest period it spreads units into (TF-039, item 8). Items 10 and 11 work out a day's limit and demand the way the usage report does. A limit and a demand both add up across days, so a schedule within every day's limit is within every week's and every month's limit in the report too. Comparing at hundredths (item 12) matches the precision the report shows. A resource with no calendar of its own needs one calendar for its limit when several projects share it, so the lowest project ID among those holding it decides (item 10).

**Calendars.** The survey found no published rule for combining resource and activity calendars (§8). An activity's dates run on the calendar TF-028 gives it, and the resource's calendar sets the hours its limit covers. A day the resource doesn't work then has a limit of zero, so work spread onto that day never fits. The usage report already marks those days as over, and under `resource_limited` the refusal (item 13) names the activity, the resource and the day.

**Roles.** A role is a pool filled by resources that have limits of their own, so checking both would count the same work twice. The survey gives no rule for pooled skills, so role limits wait for a later version (item 11).

**The finish.** AACE names both policies: resource-limited scheduling keeps every limit and lets the finish move, and time-limited scheduling keeps the finish and accepts an overload once an activity reaches its late start. Its entries give no procedure, so `time_limited` uses the same serial placement inside each activity's plain CPM float (item 14). Under `resource_limited`, an activity that fits nowhere can't be placed without breaking the guarantee, and moving it further can't help, so the project is refused with the reason (item 13), as TotalFloat refuses wherever its rules can't give a date ([ARCHITECTURE.md, Scheduling rules](../ARCHITECTURE.md#scheduling-rules)). `leveling` is off by default because leveling moves dates for reasons outside the network, and the plain CPM result stays what `schedule` gives without it.

**The overload report.** Work leveling may not move can still be over a limit under either value: two activities in progress can need more of a resource than it has. GAO asks for resource delays to be documented (pp. 57–61), and NASA warns about leveling results nobody checked (Rev. 2, pp. 131–134), so the report lists every day still over and why each activity on it stayed (item 16).

**Level float.** AACE defines level float from the finish, so item 17 measures it from the finish whatever float type the project uses. Level float compares a leveled finish with a plain CPM date. It doesn't show that the time it measures is free of resource conflicts (survey, §9), and resource-aware float, such as Kim's resource-constrained CPM, is left for a later rule.

**What set a leveled date.** Recording the resource and the activities using it on the day that ruled out the previous candidate tells a planner which work held the activity back. The lowest resource ID gives one recorded resource where several had no room, as TF-014 records the lowest relationship ID among equal causes. Every activity using that resource that day is listed, as TF-026 counts every equal cause.

**Projects opened together.** Hartmann and Briskorn combine project networks under one pool of resources (§§6.1–6.2), so projects that share resources compete for them in one order. Leveling runs once, after the plain CPM rounds of TF-031 settle, because its priorities come from those results. The survey found no preferred order between projects (§10), so none is added. Demand from projects that aren't opened is outside the calculation.

**Files and scope.** Which file fields would hold leveled dates is a question about file formats, and file settings for leveling are outside this rule, so files keep the plain CPM dates (item 20). Published comparisons of leveling methods depend on their models and instances, and the survey found no support for matching dates across products, so the leveled dates are TotalFloat's own (item 21).

## Tests

Leveling isn't implemented yet, so no test is written from this rule. The implementation issues under [#51](https://github.com/ijd5004/totalfloat/issues/51) add tests beside the engine's, such as `crates/engine/src/tests.rs`, and list them here.

## Differences

None known.
