# What TotalFloat supports

What TotalFloat does today, by area. Where a feature has a gap, it says so. [Limitations](limitations.md) covers what it doesn't do and what it refuses.

## Files

- **XER:** reads every table and field in a file, keeping the ones it doesn't use as they are. An unedited file saves back byte for byte, and an edited one changes only what you changed. Several projects in one file, and links between them, are kept.
- **New schedules:** `totalfloat new`, [schedule text](text.md) or a spreadsheet.
- **Microsoft Project XML:** [import and export](import.md), with tasks, links, resources and assignments. Costs keep the schedule's currency: the one an XER file's header names, or, where the header's name isn't a three-letter code, the `CURRTYPE` row with that name's currency type when that is a three-letter code, or the file's `CurrencyCode`.
- **Spreadsheets:** build a schedule from an `.xlsx` workbook or CSV files, update progress from a status table, export any `query` as CSV or Excel, and read edits made in an exported sheet back in.
- **Not yet:** P6 XML (PMXML), and Microsoft Project `.mpp` files.

## Calendars

- Work weeks with several shifts a day, holidays and exceptions, and exceptions inherited from a base calendar.
- Global, project and resource calendars, and all four lag calendar settings.
- Hours per day, week, month and year, which set what a day or week of duration means.
- Edits: add or remove exceptions, change the work week, add a calendar.

## Scheduling

- Forward and backward passes, all four relationship types, and positive and negative lag.
- The data date, the project's must-finish-by date and open ends, with the option to make open ends critical.
- Loops are refused, with every activity in the loop listed.
- Linked projects scheduled together, or each on its own logic (`schedule --ignore-external`).
- A scheduling log of settings, problems found and results (`schedule --log`), with what leveling did when `--level` is given.
- Resource leveling, resource-limited or time-limited, with leveled dates, level float and a report of days still over a limit beside the plain CPM dates (`schedule --level`, [TF-043](../rules/TF-043-resource-leveling.md)); resource links, resource-aware float, leveled late dates and the resource critical path ([Level resources](leveling.md#resource-aware-float-and-the-resource-critical-path)); why leveling set a date (`explain --level`), and resource usage over leveled dates (`query --usage --level`). The MCP `schedule`, `explain` and `usage` tools take `level` too, and the local app shows leveled dates, resource-aware float, the resource critical path and resource links in the grid, the Gantt, the inspector and the Resources view ([Leveling in the app](serve.md#leveling)).
- Every rule is written down, with its sources, in [docs/rules](../rules/README.md).

## Activity types

- Task dependent; start and finish milestones.
- Level of effort and WBS summary, calculated as spans. How links between two spans behave is a first version.
- Resource dependent, on one resource calendar.

## Constraints

- Start and finish on, on or before, and on or after, as primary and secondary constraints.
- Mandatory start and finish, as late as possible, and expected finish.

## Progress

- Actual dates, remaining duration, suspend and resume.
- Out-of-sequence progress under Retained Logic or Progress Override, and a list of the links progress broke.
- Update progress as planned (`edit --as-planned`).
- Duration types and percent complete types: duration, physical and units.
- [Timesheets](timesheets.md) per resource, filled in and applied as progress.

## Float and the critical path

- Total float (start, finish or smallest) and free float.
- Critical by a total-float threshold or by the longest path, with driving relationships.
- Multiple float paths, numbered by total or free float.
- Critical path drag for each activity on the longest path (`query --columns drag_hours`, and `explain --field total_float`, [TF-046](../rules/TF-046-critical-path-drag.md)).
- Tracing logic: predecessors, successors, the driving path to an activity, and [why a date is what it is](explain.md).

## Resources and costs

- Labor, nonlabor and material resources, roles, and assignments by resource or role.
- Units, prices and costs on assignments, moved by duration edits; rates that change over time.
- Resource curves and typed spreads.
- Expenses and cost accounts.
- Resource usage per week or month against each resource's limit.

## Baselines and earned value

- Compare with a baseline file or a [history](history.md) baseline, and variance reports. `query` and `check` also take an MS Project XML file as the baseline.
- Earned value: PV, EV, AC, SPI, CPI and EAC.
- Baselines stored inside an XER file aren't read yet.

## Project data

- WBS, activity codes, project codes, user-defined fields, OBS and activity notes, read and edited.
- WBS nodes added, renamed, moved and, when empty, deleted (`edit --delete-wbs`).
- Activity steps, which drive physical percent complete where the project measures by steps.
- An [EPS](portfolio.md) kept beside the schedules, with roll-ups per node.
- Global change: `edit --where FILTER --set FIELD=VALUE`.
- [Schedule checks](check.md) against your own thresholds and the thresholds a file stores on activity float and durations.

## Views and reports

- The [local app](serve.md): activity table with editing, filters, grouping and sorting; Gantt chart with logic lines and the driving path; an inspector that tags work driving its project's finish; activity network; saved layouts; print to PDF; why the finish moved between two points in the History view's Compare; the Trend view's milestone trend chart; with no file named, an empty app whose Menu opens an XER or MS Project XML file picked in the browser, a built-in sample, or a file or store opened lately ([Starting without a file](serve.md#starting-without-a-file)).
- Building a schedule in the app: activities, WBS nodes and links. Delete on an empty WBS band deletes the node. The inspector shows each assignment's units, assigns and unassigns resources and roles, sets an assignment's remaining units, sets and clears activity codes and user-defined fields, and adds, edits and deletes notes, suggesting the file's notebook topics for a new one ([Resources, codes and notes](serve.md#resources-codes-and-notes)).
- [`query`](query.md) from the command line, the [DCMA 14-point check](check.md) with nine more checks, missed tasks, the baseline execution index and the current execution index against a baseline, the total float consumption index (`check --baseline`), and [reports](report.md) from templates as Markdown, CSV or HTML.
- [Replayable edits between updates](diff.md#export-replayable-edits) for calendars including inherited base exceptions, activities, progress, constraints, code assignments and logic.
- [Schedule trends](trend.md) for stored finishes, milestones, progress and float across files or a history branch, with standalone HTML forecast charts.
- [Update briefs](brief.md): one digest of an update against the previous one, with the finish and why it moved, slipped milestones, the critical path and float, work due and not done, newly failing checks, flagged changes, and work starting in the next 21 days.
- [Finish attribution](attribute.md) for the calculated effects of progress and revisions on the finish and selected milestones, with optional ranking of activities and relationships within each step. An edit-set preview gives the withheld and alone effects of each ranked subject. History attribution measures each recorded changeset on a first-parent line.

## AI agents

- [Any agent that speaks MCP](../agents.md), such as Claude Desktop or Claude Code, through `totalfloat mcp`.
- An extension for Claude Desktop on Windows, from v0.5.1: one file to open and install, with TotalFloat inside it.
- A plugin for Codex and Antigravity, installed from this repository, that runs the `totalfloat` already installed ([Codex](../agents.md#codex), [Antigravity](../agents.md#antigravity)). T3 Code passes TotalFloat on to the agents it runs once it's added in its settings; that hasn't been tested yet ([T3 Code](../agents.md#t3-code)).
- An agent can open the local app in the person's browser on a file or a history store, with the MCP `open_app` tool ([Showing the schedule](../agents.md#showing-the-schedule)). With the extension, that needs no other install.

## History and teams

- Every change recorded, with undo, revert, branches for what-ifs, and merge ([history](history.md)).
- Portfolio and capacity across projects by resource and role.
- [Monte Carlo schedule risk](risk.md) on the finish date, with correlation, criticality, sensitivity and risk events.
- **Not yet:** a multi-user server and sign-in.
