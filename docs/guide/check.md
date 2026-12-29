# Check schedule quality

`check` runs the DCMA 14-point assessment and nine more checks. It exits `3` if any check fails.

```sh
totalfloat check plant.xer
```

Each line gives a result, a measure and how many items are outside the rule, and a failed check lists up to 50 of them. One of them, "Work on days its resources don't work", lists activities whose calendar works on a day one of their resources' calendars doesn't, such as a seven-day activity with a five-day crew. `n/a` means the file can't answer that check. Missed tasks and the baseline execution index need a baseline, which an XER export doesn't hold, so they say `n/a` until you give one with `--baseline`. So does the current execution index. The total float consumption index needs a required finish, and passes or fails only with `--baseline`; without one it gives its measure as `n/a`.

For a report to keep, use `--markdown`:

```sh
totalfloat check plant.xer --markdown
```

To send it on, write one HTML page with `--html`. It opens in any browser and can go straight into an email or a shared folder. Each project has a table of every check, with failures marked in red, then a table for each failed check of the activities or relationships it lists, up to 50:

```sh
totalfloat check plant.xer --html -o checks.html
```

`-o FILE` writes a new file and refuses one that already exists; it works with the text report and `--markdown` too. The page has its style inline and nothing else: no scripts, no links to other files and no time of writing, so the same file always gives the same page.

Change the limits with a TOML file. Anything you leave out keeps its default:

```toml
logic_percent = 3.0
high_float_days = 30.0
```

```sh
totalfloat check plant.xer --config my-thresholds.toml
```

## Against a baseline

`--baseline` names an earlier update of the same project, or the approved plan: an XER file, an MS Project XML file, or a point in a history store such as `plant.tfdb@contract`. For example, `totalfloat check update-2.xer --baseline update-1.xer`. An MS Project XML file is read as `import` reads it, without calculating: each task's Activity ID is `A` and its `ID`, such as `A12`, and its finish is its `ActualFinish`, or else its `Finish`, as the file stores them. So it matches a schedule that `import` made from MS Project. Activities match by Activity ID, and projects pair as [`query --baseline`](query.md#compare-with-a-baseline) pairs them; `--baseline-project` names the baseline's project when it has several. A baseline that lost rows when it was read is refused.

- **Missed tasks** looks at the activities whose baseline finish is on or before the data date. It counts those that finished after their baseline finish, or haven't finished. It fails over 5% (`missed_tasks_percent`).
- **Baseline execution index** is the activities finished, early ones included, over the activities whose baseline finish is on or before the data date. It fails under 0.95 (`baseline_execution_index`), and lists the activities due that haven't finished.

Both leave out level of effort, WBS summaries and milestones, and activities in only one of the two files; the measure says how many were left out.

Give the previous update as the baseline for two more:

- **Current execution index** takes the activities the previous update forecast to finish between its data date and this file's, and gives the share that finished. It fails under 0.8 (`current_execution_index`), and lists those that didn't finish. Milestones count here.
- **Total float consumption index** is (time since the start + float to the finish) / time since the start. Float runs to the required finish, and without one it says `n/a`. Under 1 the project is using float faster than time passes, and with a baseline it fails under 1.0 (`total_float_consumption_index`), a stricter limit than the critical path length index's 0.95. Without a baseline it gives the same measure as `n/a`, so a plain `check` exits as before. The measure gives the float that rate predicts at the finish, and the finish date it gives, such as `0.80, limit 1, in elapsed time; at this rate -6.0 days of float to the required finish, finishing 2026-02-10 08:00`.

In a file with several projects, one that pairs with nothing in the baseline gets `n/a` for missed tasks, the baseline execution index and the current execution index, the three that compare activities. The total float consumption index doesn't compare activities, so it still counts when a baseline is named. The MCP `check` tool takes `baseline` and `baseline_project` too.

## Your own thresholds

Add a `[[threshold]]` to the config for each rule of your own: the activities in its scope that break it are raised, and it's reported like a check, failing if any are.

```toml
[[threshold]]
name = "Float under a week"
column = "total_float_hours"
comparison = "<"
value = 40
scope = { status = ["not-started", "in-progress"] }
```

- `column`: one of [`query`](query.md)'s columns, such as `total_float_hours`, `early_finish` or `code:Phase`.
- `comparison`: `<`, `<=`, `>`, `>=`, `=` or `!=`.
- `value`: a number, text such as a date `"2026-06-30 17:00"`, or `true`/`false` for a column such as `critical`, compared with the column's value: numbers by size, text and dates as written. A value of another kind than the column holds is refused, so a rule is never silently passed. An empty value never breaks a threshold.
- `scope` (optional): `query`'s filters, by their option names without the dashes, for the activities it covers. Every activity by default.
- `name` (optional): what the report calls it; by default, the rule.

In `--json`, thresholds come under `thresholds`, one per project, as `threshold-1`, `threshold-2` and so on, in the order of the config, each listing the first 50 activities it raises in Activity ID order.

## Thresholds stored in the file

A file can hold the thresholds P6 monitors for its projects (`PROJTHRS`, each on a parameter in `THRSPARM`). `check` measures them too, after your own, as `p6-threshold-ID`, named `P6 threshold:` and the parameter's name. An activity in the threshold's WBS node, or under it, is raised when its value is below the threshold's low limit or above its high limit. Limits are hours, as P6 stores them.

```text
  FAIL P6 threshold: Total float, hours: 2 of 2 activities have total_float_hours outside 8 to 40 (2 of 2)
       TF-001, TF-002
```

Thresholds on total float, free float, remaining duration and original duration are measured. Others are listed as not applicable, saying why: one the file doesn't enable (its status isn't `TS_Enable`); one that watches WBS nodes as a whole; one that watches a window of dates; one on a start or finish variance, which needs a baseline; and one on a field not measured yet. A failed one counts towards the exit code as any check does; `stored_thresholds = false` in the config leaves the file's thresholds out.

[CHECKS.md](../CHECKS.md) lists every check, its limit and where the limit comes from. A failed check is a prompt to look, not a verdict on the schedule.
