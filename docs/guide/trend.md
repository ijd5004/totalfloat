# Follow a schedule across updates

`trend` shows the stored forecast, milestones, progress and float for each project in a series of files or changesets. Use scheduled XER files to include forecast dates and float.

```sh
totalfloat schedule update-1.xer -o scheduled-1.xer
totalfloat schedule update-2.xer -o scheduled-2.xer
totalfloat trend scheduled-1.xer scheduled-2.xer --near-critical 10d
```

Each project’s rows are ordered by data date. Files with equal dates keep their order from the command line. Projects pair by short name, then by internal project ID. A reused internal ID pairs with the project that held it most recently. Two adjacent single-project points can also carry a rename when no known project matches.

## Read a branch

```sh
totalfloat history init scheduled-1.xer
totalfloat trend scheduled-1.tfdb --json
```

Use `STORE@BRANCH` for another branch. The report walks first parents in history order and keeps the latest changeset for each project at each data date. `--from` and `--to` include the named changesets and the points between them on that line. If the latest changeset at a data date has incomplete project data, the report warns and omits its metrics.

## Read the columns

- Finish movement is in calendar days, with fractions for time of day. A positive value means a later finish.
- Progress counts activities by stored status. The project’s critical definition determines which activities are critical. Changes in that set are counted by Activity ID.
- Float summaries cover unfinished activities. A near-critical span such as `10d` uses the project calendar’s conversion. The report gives the threshold in hours, which you can use with `query --float-max` and the unfinished status filters.
- Repeat `--milestone CODE` for each milestone to track. The report uses its actual date when available and its stored early finish otherwise. An Activity ID that no point holds as a milestone gets a warning: no point has an activity with that ID, or the activity isn't a milestone.
- Forecast values are blank when the file has no stored results. The report then prompts you to run `schedule` on that point.

## Chart the forecast

```sh
totalfloat trend scheduled-1.xer scheduled-2.xer --milestone M1 --html -o trend.html
```

The page includes a chart above each project's table. Read the data date along the bottom and the forecast date up the side. A rising line shows a finish moving later. Milestone lines stop at their first achieved update. A filled dot marks the achieved point when both dates are available.

A chart needs two dated forecasts in at least one line. The table still shows the stored values when the chart has too few points. Open the standalone page in a browser or print it. Choose a new output path for each run.

Use `--markdown` for a document, `--csv` for one table, or `--json` for [totalfloat.trend/1](../schemas/trend-1.schema.json). In the JSON, each milestone reading has `achieved`: true when the milestone is completed or has an actual finish, or is a start milestone with an actual start. The MCP `trend` tool accepts `store` with optional `from` and `to`, or a list of `handles`. Use `milestones` and `near_critical` for the optional metrics. Set `format` to `"html"` to receive the standalone page.
