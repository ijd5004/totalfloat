# TF-012: XER hours and whole minutes

How TotalFloat turns the decimal hours an XER file stores into the whole minutes it calculates with, and writes minutes back as hours.

## Statement

1. TotalFloat counts time in whole minutes ([ARCHITECTURE.md, Data model](../ARCHITECTURE.md#data-model)). An hours value that is an exact whole number of minutes is that number of minutes.
2. An hours value with six to 40 decimal places that equals a whole number of minutes divided by 60, rounded to nearest (half away from zero) or cut off toward zero at the value's own number of places, is that number of minutes. The check uses the value's decimal digits and integer arithmetic only, with no tolerance.
3. Any other hours value is not read. A value the model needs, such as an activity's original duration, leaves its row out of the model, and the import lists every row it left out. A value the model can do without, such as a stored float, is left empty, and the import reports it. In both cases the file keeps the value as written.
4. An empty `TASKPRED.lag_hr_cnt` cell is a lag of zero. A lag that items 1 and 2 don't read but that is a number of hours, such as `2.64` (158.4 minutes), is the nearest whole number of minutes, half a minute away from zero: `2.475` is 149 minutes and `-2.475` is -149. The value is read with its decimal digits and integer arithmetic only, up to 38 decimal places once trailing zeros are dropped. Each lag read this way gets a warning that names its row, the relationship and its two activities' IDs, the value as written and the minutes used, for the first 20, with a count of the rest when there are more, as item 7 lists refused rows: in `schedule`'s report, and on standard error from `check`, `query` and `export`. The file keeps the value as written (item 6). Any other lag, such as text that isn't a number, a value with more than 38 decimal places or one too large for the model, leaves the relationship out, as item 3 says.
5. A number of minutes whose hours end in a finite decimal is written as those exact hours. Any other number is written at six decimal places, rounded to nearest with integer arithmetic. Every value written this way reads back as the same number of minutes under items 1 and 2.
6. Cells an edit doesn't change keep their original spelling, including cut-off values and empty lags.
7. A project that lost a task or a relationship under item 3 or 4 isn't calculated. TotalFloat refuses it and names each row it left out, the first 20 when there are more: the table and row, the relationship's ID and its two activities' IDs (or the activity's ID), and the field it couldn't read with that field's value as written, or the other reason it was left out, such as an activity at one end that was left out itself. A lag that can't be read is never calculated as zero. Durations and other hours values aren't rounded: item 4's rounding is for lags only.
8. An activity's original or remaining duration (`TASK.target_drtn_hr_cnt`, `TASK.remain_drtn_hr_cnt`) below zero is not read, and leaves its row out as item 3 says; item 7 then applies. A lag may be negative.

## Options

None.

## Sources

- `observed-file`: hours values in the corpus's P6 exports that aren't an exact number of minutes are all a whole number of minutes divided by 60, written at six or more decimal places: most rounded, the rest cut off. In the activity checked against its stored dates, the dates span the same whole number of minutes. Items 1 and 2.
- `observed-file`: some corpus P6 exports hold relationships with an empty lag cell. Read as a lag of zero, those relationships give the stored early dates of the activities they lead to; left out, they don't. Item 4.
- `observed-file`: every `TASKPRED.lag_hr_cnt` cell in the corpus's XER files is a whole number of minutes or empty, so no corpus file has a lag item 4 rounds or leaves out. Hours values that aren't whole minutes are written at 6 or 11 to 14 decimal places. Items 2 and 4.
- `observed-file`: no `TASK.target_drtn_hr_cnt` or `TASK.remain_drtn_hr_cnt` cell in the corpus's XER files is below zero. Item 8.
- `own-choice`: items 3, 5, 6, 7 and 8, and in item 4 reading a lag that is a fraction of a minute as the nearest minute, with a warning ([#102](https://github.com/ijd5004/totalfloat/issues/102)); the reasoning is under Rationale. The maintainer approved rounding to the nearest minute on 2026-12-26, with the warning in `check`, `query` and `export` as well as `schedule`.

## Rationale

Minutes divided by 60 rarely terminate in decimal, so a file that stores hours must round or cut off most of them. Recognizing exactly those two spellings at the precision the file used recovers the minutes the file meant, and nothing else (item 2). A value that is neither is a real fraction of a minute, which TotalFloat doesn't represent, so it reports the value and keeps it in the file as written (item 3).

A duration below zero has no meaning as an amount of work, and no corpus file holds one, so it marks a damaged file. Reading it would show a negative original duration with no warning, or leave the engine to refuse the project without naming the activity, so the row is left out and named like any other value that can't be read (item 8).

An empty lag is how the files write no lag, and reading it that way restores the relationship (item 4). Item 2 accepts six decimal places or more, up to 40, so six is the shortest spelling that reads back, and a file TotalFloat writes always reads back the same (item 5). Values nobody edited keep their spelling, so a file changes only where the planner changed it (item 6).

A lag decides how soon a successor may start or finish. Reading one that can't be read as zero would move its successor earlier by up to the whole lag, and could change the critical path. Those dates would belong to a network the file doesn't hold, and nothing in the results would mark which dates rest on the guess. A warning about it sits among other diagnostics and is easy to miss once the results are exported or compared. So the project is refused (item 7). The refusal names the relationship, its activities and the value, so the person who made the file can correct it there and export again, even when the file can't be shared.

A lag that is a real fraction of a minute is a different case (item 4). A file can hold one with no rounding error involved: a lag entered as 0.33 days on a 7.5-hour day is 2.475 hours, 148.5 minutes. Read as the nearest minute, the lag changes by at most half a minute, and dates are shown and written to the minute. A successor's date can move further when the lag then ends on the other side of a break in its calendar, such as the end of a working day. Refusing the whole project for that costs far more than the rounding. The warning names the relationship, the value as written and the minutes used, so the rounding stays visible, and the file keeps the value. Rounding half a minute away from zero is how item 2 rounds. Refusal stays the answer for a lag that isn't a number, or that has more decimal places than the integer arithmetic reads, which no file is known to hold. A named option to refuse instead was considered and left out: its only other value refuses the project, and a person would first have to find it from that refusal. Durations keep item 3's rule until a file shows one that isn't whole minutes ([#102](https://github.com/ijd5004/totalfloat/issues/102)).

## Tests

- `crates/xer/src/mapping/tests.rs`: `export_precision_recognition_is_exact_at_the_tokens_scale` (items 1 and 2), `strict_minute_conversion_never_rounds_or_invents_required_duration` and `optional_nonminute_float_remains_raw_instead_of_fabricated_minutes` (item 3), `a_negative_activity_duration_leaves_its_row_out` (item 8), `empty_relationship_lag_is_zero_but_malformed_lag_is_omitted` and `a_fraction_of_a_minute_is_read_as_the_nearest_minute_with_a_warning` (item 4).
- `crates/xer/src/typed/tests.rs`: `hours_round_to_the_nearest_minute` and `nearest_minutes_rounds_half_away_from_zero` (item 4).
- `crates/xer/src/network.rs`: `unreadable_lags_are_listed_row_by_row` (items 3, 4 and 7).
- `crates/cli/tests/cli.rs`: `a_lag_that_is_a_fraction_of_a_minute_is_read_as_the_nearest_minute`, `check_query_and_export_warn_about_a_rounded_lag` and `a_rounded_lag_keeps_its_spelling_in_a_written_file` (items 4 and 6); `crates/cli/src/loaded.rs`: `a_lag_that_isn_t_read_says_why` (items 4 and 7).
- `crates/cli/tests/cli.rs`: `schedule_names_each_relationship_whose_lag_cant_be_read`, `export_lists_relationships_left_out_on_the_terminal`, `an_edit_keeps_the_refusal_and_its_rows`, `a_refusal_names_the_value_after_a_thousand_other_warnings` and `a_refusal_lists_at_most_twenty_rows` (item 7), `a_negative_duration_is_refused_with_its_value` (items 7 and 8).
- `crates/xer/src/patch/tests.rs`: `every_minute_formatter_reads_back_including_model_limits` and `nonterminating_lag_is_written_and_reads_back_exactly` (item 5), `precision_and_empty_lag_source_spellings_survive_unrelated_edits` (item 6).
- `crates/xer/tests/corpus_raw.rs`: `corpus_model_accounts_for_every_raw_row` (item 3).

## Differences

- MS Project XML stores durations and work as ISO 8601 durations, such as `PT8H0M0S`, and lag in tenths of a minute ([MSPDI schema](sources.md#msp-xml-schema), Task elements, `Duration` and `LinkLag`).
