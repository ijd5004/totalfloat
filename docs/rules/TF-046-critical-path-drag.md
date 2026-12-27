# TF-046: Critical path drag

How much each activity's remaining work adds to the project's finish.

## Statement

1. **Drag** is how much an activity's remaining work adds to the project's finish. The project's finish here is the latest early finish of its own work, where its longest path ends (TF-026, item 2).
2. **Measuring it.** The project is calculated again with everything the same except the activity's remaining duration, which is set to zero. Drag is the working time on the activity's calendar (its own, or its resources' for a resource-dependent activity, TF-028) from the finish this gives to the project's finish. When the finish comes no earlier, drag is zero.
3. Drag is never more than the activity's remaining duration.
4. Only unfinished activities on the longest path (TF-026) with remaining duration are calculated again. Other unfinished activities, milestones and activities with no remaining duration have zero drag.
5. Finished activities, level of effort and WBS summaries have no drag.
6. Drag is measured without leveling, whatever leveling the project asks for, and with the project's other options. Projects loaded with it feed each calculation as they feed the project's own (TF-030).
7. In a network of finish-to-start links with no lags, on one calendar, with no constraints, no expected finishes (TF-018), no deadline and open ends not made critical (TF-026, item 8), so that total float is measured from the project's finish, items 2 and 3 give the activity's remaining duration when nothing runs beside it, and otherwise the lesser of that and the least total float of the work running beside it. Where two paths tie for the finish, an activity on only one of them has zero drag, since the other path still holds the finish; an activity both paths go through keeps its drag.
8. Through start-to-start and finish-to-finish links, drag is only what the finish gains: work tied to the activity's start, or a finish-to-finish successor's own duration, can still hold the finish back once the activity's work is gone. When taking the work away makes the finish later, drag is zero (item 2).
9. `query` gives drag as the `drag_hours` column, in hours, and `explain ACTIVITY --field total_float` gives it for an activity on the longest path.

## Options

None.

## Sources

- `standard`: [Wikipedia, Critical path drag](sources.md#wikipedia-drag), Definition and Computing drag: drag is how much an activity on the critical path adds to the project's duration, never more than its duration; with finish-to-start links it is the lesser of the duration and the least float of parallel work; activities off the critical path add nothing. Items 1, 3, 4 and 7.
- `standard`: [AACE 10S-90](sources.md#aace-10s-90), LONGEST PATH: the longest path is the chain of activities that sets the project's duration. Items 1 and 4.
- `standard`: [Lyaschenko (2024)](sources.md#lyaschenko-2024), pp. 3–5: Devaux's definitions and the parallel-float formula, zero off the critical path, and drags that don't add up. Items 1, 4 and 7. Pp. 5–9: drag is worked out by setting the activity's duration to zero, and is best given in the unit of its duration and float. Item 2. Pp. 10–12: through finish-to-finish and start-to-start logic, removing an activity can lengthen the project, and the first definition gives zero drag there. Item 8. Pp. 16–18: drag without resource limits can mislead where there are limits. Item 6.
- `own-choice`: items 5, 6 and 9, comparing the finish date in item 1, the cap in item 3, and computing only the longest path in item 4; the reasoning is under Rationale.

Devaux's own book, *Total Project Control* (Wiley, 1999), where drag was defined, was not read. Neither was his article "The Drag Efficient" (*Defense AT&L*, January–February 2012), which couldn't be fetched. The sources read are the three above: the Wikipedia article, AACE 10S-90 and Lyaschenko (2024). Devaux's definitions come into this rule only as the Wikipedia article and Lyaschenko restate them.

## Rationale

Taking the activity's work away and calculating again applies the definition directly, so it holds for every link type, lag, calendar and constraint the engine handles (items 2 and 8). The parallel-float formula in item 7 is the same answer for the networks it names, which is how the tests check it. Outside them the two can differ, and the calculation is the rule: an expected finish the engine honours, for example, keeps the activity's finish where it is when its remaining duration is set to zero (TF-018), so its drag is zero though the formula would give its remaining duration. Each calculation after the first reuses whatever the change doesn't reach, so the cost is close to one pass over the work each activity leads to.

Drag is compared with the activity's own duration, so it is measured in the same working time: the activity's calendar (item 2). When the work that ends the path runs on a calendar with hours the activity's calendar doesn't have, the finish can come earlier by more working time on the activity's calendar than the work taken away. The cap keeps drag to the part of the activity's own work that holds the finish back (item 3).

Finished work has no remaining work to take away, and level of effort and WBS summaries measure other work, so none of them has drag (item 5). An activity with nothing left to do adds nothing (item 4).

Drag compares the project's finish, so work that only moves the project's start doesn't count (item 1). Where removing an activity makes the finish later, Devaux's first definition as Lyaschenko restates it, the time an activity adds to the project, gives zero, and that is what TotalFloat reports; the second, the time removing it saves, would give a negative number (item 8).

With several calendars, work off the longest path can sometimes shorten the project too. Calculating every activity again would cost one calculation per activity, so only the longest path is calculated, where the finish is set, and the rest have zero drag (item 4).

Under leveling, the finish and the path depend on resource limits as well as logic, and a leveled drag would need a leveled calculation for each activity. Drag is measured on the logic alone, and [limitations.md](../guide/limitations.md) says so (item 6).

## Tests

`crates/engine/src/drag_tests.rs`: `drag_is_the_least_of_the_duration_and_the_parallel_float` (items 2, 4 and 7), `where_two_paths_tie_neither_has_drag` (item 7), `drag_counts_only_what_the_finish_gains_through_start_and_finish_links` (items 2 and 8), `drag_is_working_time_on_the_activitys_calendar` (item 2), `drag_is_never_more_than_the_remaining_duration` (item 3), `finished_work_and_spans_have_no_drag` (items 4 and 5), `drag_ignores_leveling` (item 6). `crates/cli/tests/drag.rs`: `query_gives_each_activitys_drag`, `all_columns_leave_drag_out`, `explain_gives_drag_with_total_float_on_the_longest_path` (item 9). `crates/cli/tests/corpus_drag.rs`: `drag_stays_within_the_remaining_duration_on_every_corpus_file` (items 3 to 5).

## Differences

- [Lyaschenko (2024)](sources.md#lyaschenko-2024), pp. 5–7 and 10–12, describes software that gives drag to work off the critical path across calendars, and negative drag where removing an activity lengthens the project. TotalFloat gives zero for both (items 4 and 8). The paper also defines drag on a lag and an elapsed drag in calendar time; TotalFloat gives neither.
