# Schedule checks

`totalfloat check <file>` runs the 14 checks of the DCMA assessment and seven more. It reports a result, a measure and the offending activities or relationships for each one, up to 50 listed. It exits `3` if any check fails.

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

An XER export doesn't hold a baseline, so checks 11 and 14 are `n/a` unless `--baseline` names one: an earlier update or the approved plan, as a file or a history store's point. Activities match by Activity ID. A baseline finish is the baseline activity's actual finish, or else its early finish as the baseline stores it, compared with the current file's data date and actual finishes to the minute. Both checks leave out level of effort, WBS summaries and milestones, as PASEG §10.4.4 says programs typically do, and activities in only one of the two files, and say how many they left out. An activity counts as finished when its status is completed, in both checks. In a file with several projects, a project that pairs with nothing in the baseline gets `n/a` for both, with the reason, also when `--project` picks it alone; a baseline that pairs with no project in the file is refused. Check 14 counts every finished activity, those that finished before their baseline finish included, as the source's ratio does. Check 12 delays the first unfinished activity on the engine's longest path that isn't a milestone or a span by 600 days, at its calendar's hours per day, and passes when the project's network finish moves later. The network finish comes from the forward pass, so the delayed schedule is calculated through that pass only. The check is `n/a` when the schedule or that pass can't be calculated. Check 13 needs a required finish, `PROJECT.plan_end_date`. Check 8 uses original duration because the file has no baseline duration, and it doesn't apply the source's planning-window filter.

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

## Thresholds

Pass a TOML file with `--config`. Anything left out keeps its default, and an unknown key is an error:

```toml
logic_percent = 3.0
high_float_days = 30.0
hours_per_day = 10.0
```

## Sources

The 14 checks and their limits come from DCMA's own public description of the assessment, the *EVMS Program Analysis Pamphlet* (DCMA-EA PAM 200.1, §4), a U.S. government work ([rules/sources.md](rules/sources.md#dcma-14pt)), and the [GAO schedule guide's DCMA page](https://gaoinnovations.gov/schedule-guide/dod-defense-contract-management-agency.html). The further checks and their limits are TotalFloat's own additions. Which constraints count as hard varies between sources. All of these are defaults to adjust, and the assessment is a review aid, not a pass or fail on a schedule's quality.
