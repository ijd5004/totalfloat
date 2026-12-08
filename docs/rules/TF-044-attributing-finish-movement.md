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

7. For ranking, group a step's edits into subjects. A subject holds all edits to one activity or one relationship. A relationship is identified by the predecessor, successor and relationship type. Keep project-level edits, including the data date, in every run.
8. For each measured subject, calculate the cumulative replay through the current step with that subject withheld. Withholding an activity's addition or deletion also withholds the step's relationship edits that touch it. Leave the earlier steps in place.
9. The withheld effect is the date with the full step less the date with the subject withheld. Measure it in working hours on the same calendars as the step. If a withheld run is refused, report the refusal and leave its effects empty.
10. When capping the number measured, take subjects with the least total float after the step first. A relationship uses the lesser of its endpoints' available floats. Subjects with no float follow those with float. Rank the measured subjects by the absolute size of their effect on the finish, largest first, with unavailable effects last. Break ties in both orderings by Activity ID, then by successor and relationship type for relationships with the same predecessor.

11. For an edit set, use the same preview as `edit --dry-run`. The edit set and command options form one step. The preview calculates the original and edited schedules and refuses the same batches as `edit`.
12. Rank subjects in the edit set by the withheld effect. Also measure each subject alone. Use the relationship each edit resolves to when grouping, including its inferred type. Apply a subject’s own edits and the earlier edits that create records they need, including prerequisites of those edits. Apply those edits in their original order. The alone effect is that result less the original finish or milestone. Measure it on the same working calendar as the step.
13. Use the command options, including a data date or progress as planned, in each trial. When withholding an edit that creates a name, also withhold edits that depend on it. A refused trial leaves that effect empty and reports the reason.

14. For a history range, follow the ending changeset's first parents back to the starting changeset. Calculate each snapshot. For every changeset after the start, measure its calculated dates against its first parent's calculated dates. Apply the same measurement basis through the range, using the default calendar from the project’s first snapshot in the range and the activity calendar from the first snapshot holding the milestone. When a date is missing, that movement is unavailable. Keep the same project or activity identity when it returns after a gap.
15. For an import, also replay the changes between its parent and its snapshot using items 1–6. Measure the breakdown on the range's calendars. The replayed effects plus any residual give the import's movement when the dates are available. If replay fails, report the reason beside the import's calculated movement.

## Options

Ranking is opt-in for two updates. Edit sets are ranked by default. The default measurement cap is 500 subjects per step. A cap of zero measures all subjects. The default report displays up to 10 ranked subjects per step. The report gives the measurement count and how many subjects the cap left out.

## Sources

- `standard`: [AACE 29R-03](sources.md#aace-29r-03), as described in AACE's public half-step course abstract: isolating reported progress from schedule revisions in item 2.
- `own-choice`: Items 1–15. TotalFloat defines the ordering, replay, measurement basis, residual, and ranking.

## Rationale

Measuring progress first separates changes in the work reported since the earlier update from revisions to the remaining plan. Revisions use a fixed order because the same edits can have different effects in a different order. Replaying the cumulative set in command order preserves dependencies between edits once they are introduced. A fixed measurement calendar gives every step the same working-time basis, even when an edit changes a calendar. The residual keeps the calculated effect of omissions visible. Withholding one subject measures its effect in the presence of the other subjects. If two parallel paths each slip by two days, restoring either one leaves the other driving the same finish. Each withheld effect is zero and the step still slips by two days. Report the step effect alongside the ranking. The alone effect answers how a subject would change the schedule with just its prerequisites in place. History calculates the recorded snapshots so that a revert or merge can be measured without replaying its commands.

## Tests

- `crates/cli/src/attribute/tests.rs`: `progress_and_new_logic_move_finish_in_separate_steps`.
- `crates/cli/src/attribute/tests.rs`: `step_effects_add_to_the_replayed_movement`.
- `crates/cli/src/attribute/tests.rs`: `unavailable_calendar_has_a_residual`.
- `crates/cli/src/attribute/tests.rs`: `refuses_the_step_that_introduces_a_loop`.
- `crates/cli/tests/cli.rs`: `attribution_keeps_as_planned_updates_in_progress_and_is_repeatable`.
- `crates/cli/src/attribute/tests.rs`: `rank_measures_driving_and_non_driving_progress`.
- `crates/cli/src/attribute/tests.rs`: `rank_reports_each_parallel_driver_with_zero_withheld_effect`.
- `crates/cli/src/attribute/tests.rs`: `rank_withholds_relationships_when_the_subject_adds_an_activity`.
- `crates/cli/src/attribute/tests.rs`: `rank_caps_measurements_by_float_then_activity_code`.
- `crates/cli/src/attribute/tests.rs`: `rank_shows_a_refused_trial_beside_available_effects`.

- `crates/cli/tests/cli.rs`: `attribute_edit_set_matches_dry_run_and_ranks_signed_effects`.
- `crates/cli/tests/cli.rs`: `attribute_edit_set_refuses_the_same_batch_as_edit`.
- `crates/cli/tests/cli.rs`: `attribute_edit_set_restores_transitive_prerequisites`.
- `crates/cli/tests/cli.rs`: `attribute_edit_set_resolves_relationship_subjects`.
- `crates/cli/tests/history.rs`: `attribute_edit_set_leaves_the_history_unchanged`.

- `crates/cli/tests/history.rs`: `attribute_history_reports_each_edit_and_undo_in_first_parent_order`.
- `crates/cli/tests/history.rs`: `attribute_history_includes_an_import_breakdown`.
- `crates/cli/tests/history.rs`: `attribute_history_refuses_points_on_different_lines`.
- `crates/cli/tests/history.rs`: `attribute_history_reconnects_a_project_restored_by_undo`.
- `crates/cli/tests/history.rs`: `attribute_history_keeps_a_renamed_milestone_when_its_old_code_is_reused`.

## Differences

None known.
