# Schedule checks

`totalfloat check <file>` runs the 14 checks of the DCMA assessment and nine more. It reports a result, a measure and the offending activities or relationships for each one, up to 50 listed. It exits `3` if any check fails.

```sh
totalfloat check plant.xer                  # readable summary
totalfloat check plant.xer --markdown       # a report to keep
totalfloat check plant.xer --html -o c.html # one HTML page to send on
totalfloat check plant.xer --json           # totalfloat.check/1
totalfloat check plant.xer --config my.toml
```

A check that the file can't answer says `n/a`. It never passes by default.

Float and dates are the values stored in the file, and the engine's where the file has none. Durations convert to days with the calendar's hours per day, or `hours_per_day` if it has none. "Unfinished" leaves out completed work, level of effort and WBS summaries.

## DCMA 14-point

| # | Check | Counts | Out of | Default limit | Config key |
|---|---|---|---:|---:|---|
| 1 | Logic | Missing a predecessor or successor | Unfinished activities | 5% | `logic_percent` |
| 2 | Leads | Negative lag | Relationships | 0% | `leads_percent` |
| 3 | Lags | Positive lag | Relationships | 5% | `lags_percent` |
| 4 | Relationship types | Not finish-to-start | Relationships | 90% finish-to-start | `finish_to_start_percent` |
| 5 | Hard constraints | Start on, finish on, either on-or-before, either mandatory | Unfinished activities | 5% | `hard_constraints_percent` |
| 6 | High float | Total float over 44 days | Unfinished with float | 5% | `high_float_days`, `high_float_percent` |
| 7 | Negative float | Total float below zero | Unfinished with float | 0% | `negative_float_percent` |
| 8 | High duration | Original duration over 44 days | Unfinished activities | 5% | `high_duration_days`, `high_duration_percent` |
| 9 | Invalid dates | Actuals after the data date, or forecasts before it | All activities | 0% | none |
| 10 | Resources | Work with no resource | Unfinished with work | 0% | `resources_percent` |
| 11 | Missed tasks | Finished after the baseline finish, or not finished, with `--baseline` | Activities whose baseline finish is on or before the data date | 5% | `missed_tasks_percent` |
| 12 | Critical path test | Delays a longest-path activity 600 days and checks the finish moves | | Finish moves | none |
| 13 | Critical path length index | (Length + float to the required finish) / length, in elapsed time | | 0.95 | `critical_path_length_index` |
| 14 | Baseline execution index | Activities finished over activities due, with `--baseline` | Activities whose baseline finish is on or before the data date | 0.95 | `baseline_execution_index` |

An XER export doesn't hold a baseline, so checks 11 and 14 are `n/a` unless `--baseline` names one: an earlier update or the approved plan, as an XER file, an MS Project XML file or a history store's point. Activities match by Activity ID. A baseline finish is the baseline activity's actual finish, or else its early finish as the baseline stores it; in an MS Project XML file, a task's `ActualFinish`, or else its `Finish`. Each is compared with the current file's data date and actual finishes to the minute. Both checks leave out level of effort, WBS summaries and milestones, as PASEG §10.4.4 says programs typically do, and activities in only one of the two files, and say how many they left out. An activity counts as finished when its status is completed, in both checks. In a file with several projects, a project that pairs with nothing in the baseline gets `n/a` for both, with the reason, also when `--project` picks it alone; a baseline that pairs with no project in the file is refused. Check 14 counts every finished activity, those that finished before their baseline finish included, as the source's ratio does. Check 12 delays the first unfinished activity on the engine's longest path that isn't a milestone or a span by 600 days, at its calendar's hours per day, and passes when the project's network finish moves later. The network finish comes from the forward pass, so the delayed schedule is calculated through that pass only. The check is `n/a` when the schedule or that pass can't be calculated. Check 13 needs a required finish, `PROJECT.plan_end_date`. Check 8 uses original duration because the file has no baseline duration, and it doesn't apply the source's planning-window filter.

## Further checks

| Check | Counts | Default limit | Config key |
|---|---|---:|---|
| Open ends | Unfinished activities with no predecessor or no successor, excusing one project start and one project finish | None allowed | none |
| Out-of-sequence progress | Relationships broken by recorded progress | None allowed | none |
| Constraints overriding logic | Mandatory dates on activities with a predecessor | None allowed | none |
| Long lags | Lag or lead over 44 days | None allowed | `long_lag_days` |
| Start-to-finish relationships | Any | None allowed | none |
| Float lost to a calendar gap | Unfinished activities whose float differs from the true value, listing both numbers ([TF-032](rules/TF-032-float-across-calendar-gaps.md)) | 5% | `calendar_gap_percent` |
| Work on days its resources don't work | Unfinished activities with a resource whose calendar has no work on a day the activity works, from the remaining early start, not before the data date, to the remaining early finish. Each lists its calendar, and each such resource with its calendar and the first such day. A resource with no calendar of its own is on its project's default calendar. Out of unfinished activities with a resource and remaining early dates. Leveling skips those days ([TF-043](rules/TF-043-resource-leveling.md), item 9) | None allowed | none |
| Current execution index | With `--baseline` given as the previous update: of the activities whose baseline finish falls after the baseline's data date and on or before this file's, the share that finished by this file's data date. Lists those that didn't | 0.8 | `current_execution_index` |
| Total float consumption index | (Time since the start + float to the required finish) / time since the start, in elapsed time, passing or failing only with `--baseline`. The measure adds the float that rate predicts at the finish, and the finish date it gives | 1.0 | `total_float_consumption_index` |

The current execution index reads `--baseline` as the previous update, the file whose data date starts the status period. It is `n/a` without one, when either file has no data date, when the baseline's data date isn't before this file's, and when the baseline forecast nothing to finish in the period. Activities match by Activity ID as in checks 11 and 14, and it leaves out level of effort and WBS summaries, and keeps milestones, since a milestone the update forecast is work it committed to. It counts an activity as finished when its status is completed and its actual finish, if any, is on or before this file's data date.

The total float consumption index runs from the earliest actual start, or the planned start if nothing has started, to the data date. Float runs from the stored finish, or the engine's, to the required finish, `PROJECT.plan_end_date`. It predicts the float at the finish as the project's duration times (index − 1), and the finish date as the required finish less that float. A predicted finish before the data date is left out of the measure. It is `n/a` with no required finish, with no start, finish or data date, when no time has passed since the start, and when the required finish isn't after the start. Without `--baseline` it is `n/a` too, with its measure and "it counts with a baseline", so a plain `check` exits as it did before the check was added. Its limit, 1.00, is stricter than check 13's 0.95: an index of 0.97 passes check 13 and fails this one.

## Thresholds

Pass a TOML file with `--config`. Anything left out keeps its default, and an unknown key is an error:

```toml
logic_percent = 3.0
high_float_days = 30.0
hours_per_day = 10.0
```

## Sources

The 14 checks and their limits come from DCMA's own public description of the assessment, the *EVMS Program Analysis Pamphlet* (DCMA-EA PAM 200.1, §4), a U.S. government work ([rules/sources.md](rules/sources.md#dcma-14pt)), and the [GAO schedule guide's DCMA page](https://gaoinnovations.gov/schedule-guide/dod-defense-contract-management-agency.html). The current execution index and the total float consumption index come from PASEG §10.4.5 and §10.4.6 ([rules/sources.md](rules/sources.md#ndia-paseg)). PASEG suggests keeping the current execution index above 80%, and reads a total float consumption index below 1.00 as a sign the project may not finish on time; those are the default limits. The other further checks and their limits are TotalFloat's own additions. Which constraints count as hard varies between sources. All of these are defaults to adjust, and the assessment is a review aid, not a pass or fail on a schedule's quality.
