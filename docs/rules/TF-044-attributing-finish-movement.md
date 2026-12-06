# TF-044: Attributing finish movement

Attribution measures how progress and revisions move the calculated finish and selected milestones between two updates of a project.

## Statement

1. Pair the projects as `diff` pairs them. Calculate each project at both ends with its own settings. Obtain the replayable edits and omissions from the same comparison used by `diff --commands`.
2. Introduce edits in this order:
   1. **Progress.** The data date, actual dates, percent complete, remaining duration of work started by the later update, and suspension dates.
   2. **Calendars.** Calendar definitions, including working weeks, exceptions and hours per period.
   3. **Activities.** Activity additions, deletions and type changes, plus all edits to added activities and every relationship touching an added or deleted activity. Include any new WBS nodes and activity code entries those additions require.
   4. **Logic.** Other relationship additions, removals and changes.
   5. **Durations.** Duration edits for activities that have yet to start in the later update.
   6. **Constraints.** Constraints and expected finish.
   7. **Other.** The remaining edits.
3. At each step, replay the edits introduced so far from the earlier input, in command document order. Calculate the resulting network. A step without edits or a data-date change keeps the preceding result and has zero effect. If replay or calculation refuses a step, stop and name it.
4. Measure movement as the new date less the preceding date, in working minutes. Use the earlier project's default calendar for the finish and the earlier activity's calendar for a milestone throughout the comparison. Use the later calendar for a milestone added in the later update. This fixed basis makes the step effects add up to the replayed movement when all dates and the measurement calendar are available. Report hours from those minutes. A positive effect is later.
5. Use a milestone's actual date when available and its calculated early finish otherwise. For a requested task, use its actual finish or calculated early finish. A movement requiring a missing date or a missing measurement calendar is omitted. The stored date for a milestone uses its actual date or stored early finish.
6. Report the stored and calculated dates of both inputs, the date after replay, and the residual from that date to the later calculated date, measured on the same basis. Report the omissions so the reader can see what the replay could not carry.

## Options

None.

## Sources

- `standard`: [AACE 29R-03](sources.md#aace-29r-03), as described in AACE's public half-step course abstract: isolating reported progress from schedule revisions in item 2.
- `own-choice`: Items 1–6. TotalFloat defines the ordering, replay, measurement basis, and residual.

## Rationale

Measuring progress first separates changes in the work reported since the earlier update from revisions to the remaining plan. Revisions use a fixed order because the same edits can have different effects in a different order. Replaying the cumulative set in command order preserves dependencies between edits once they are introduced. A fixed measurement calendar gives every step the same working-time basis, even when an edit changes a calendar. The residual keeps the calculated effect of omissions visible.

## Tests

- `crates/cli/src/attribute/tests.rs`: `progress_and_new_logic_move_finish_in_separate_steps`.
- `crates/cli/src/attribute/tests.rs`: `step_effects_add_to_the_replayed_movement`.
- `crates/cli/src/attribute/tests.rs`: `unavailable_calendar_has_a_residual`.
- `crates/cli/src/attribute/tests.rs`: `refuses_the_step_that_introduces_a_loop`.
- `crates/cli/tests/cli.rs`: `attribution_keeps_as_planned_updates_in_progress_and_is_repeatable`.

## Differences

None known.
