# Compare two updates

`diff` shows what changed between two versions of a schedule. Give the earlier file first.

```sh
totalfloat diff update-1.xer update-2.xer
```

```text
Project rel-fs-negative: finish none
  activities: 0 added, 0 deleted, 2 changed
  relationships: 0 added, 0 deleted, 1 changed lag
  critical: 0 joined, 0 left; milestones moved: 0; flagged: 0
```

It compares activities, durations, progress, constraints, calendars, codes and relationships, along with milestone and finish movement and who joined or left the critical path. Both files are read as stored, so schedule them first if you need fresh dates.

Activities match by Activity ID, then by internal ID, so a renumbered activity shows as a change.

Some changes are flagged for a look, and `diff` then exits `3`:

- a critical activity got shorter by more than progress and the time between updates can explain
- logic was removed from critical work
- an activity gained a constraint
- critical work moved to another calendar
- an actual date already recorded reads differently
- a project is only in the earlier file
- a file lost a project's rows when it was read, so that project wasn't compared

For the full list of changes, use `--markdown` for a report or `--json` for scripts:

```sh
totalfloat diff update-1.xer update-2.xer --markdown
```

```sh
totalfloat diff update-1.xer update-2.xer --json
```

## Export replayable edits

Use `--commands` to turn the comparison into an edit document. Give a new path with `-o`, or omit it to print the document.

```sh
totalfloat diff update-1.xer update-2.xer --commands -o update-edits.json
totalfloat edit update-1.xer --edits update-edits.json -o replayed-update.xer
```

With several projects, give `--project` the earlier file's numeric project ID from `inspect`. The document carries edits in replay order and a changed data date in its options. Add `--json` for the [report](../schemas/diff-commands-1.schema.json), which contains the [command document](../schemas/command-1.schema.json) and `not_carried`. Without `--json`, the warnings go to standard error. Read the warnings before using the document. An empty document with no data-date change has nothing to replay.

Calendars pair by name and type. The document adds a project calendar that only the later file holds, before any activity that uses it, by copying the calendar whose work week is closest. For each editable paired or added calendar, it sets the changed days of the work week, adds and removes exceptions, and sets the hours per day, week, month and year. `not_carried` names any calendar the edits can't match: one only in the earlier file, a global or resource calendar only in the later file, and a changed type, default flag, base calendar or cleared hours count.

The document edits the base calendar in a chain. Calendars built on it inherit the base's edited exceptions when the file is read. `not_carried` names dependent calendars with changed local overrides or other differences that remain after inheritance.

`not_carried` names each other difference the edits leave out, by its kind and name: a resource, role, assignment, resource curve, expense, step, note, user-defined field, OBS node, project code, cost account, expense category or notebook topic, among others.

In MCP, pass `commands: true` to `diff` for the same report. Pass `project` when a handle has several projects.

## Measure against a baseline

`variance` measures an update against a baseline, such as the approved plan or last month's update, and gives the facts a monthly narrative needs:

```sh
totalfloat variance update-2.xer --baseline update-1.xer
```

For each project it gives:

- **The finish:** the project finish and its variance.
- **Milestones:** each milestone and its variance, latest first.
- **Slips and float:** the largest finish slips and the largest losses of total float. `--top` says how many, and the default is 10.
- **The critical path:** what joined it and what left it.
- **Counts:** activities added and deleted, and how many relationships, durations and constraints changed.

A variance is the baseline less the current date, in working hours on the activity's own calendar, or the project's calendar for its finish, so a negative variance is late. Activities match by Activity ID, and projects pair as `diff` pairs them. `--json` gives schema `totalfloat.variance/1` ([docs/schemas/variance-1.schema.json](../schemas/variance-1.schema.json)), and MCP has the same as `variance`.

For a report to keep or send on, `--markdown` prints the same facts as Markdown tables, and `--html` writes them as one HTML page, with late variances marked in red:

```sh
totalfloat variance update-2.xer --baseline update-1.xer --markdown
```

```sh
totalfloat variance update-2.xer --baseline update-1.xer --html -o variance.html
```

Each project's section starts with its code and name, its data date, and the baseline with its data date. `-o FILE` writes a new file and refuses one that already exists. The page has its style inline and nothing else: no scripts, no links to other files and no time of writing, so the same files always give the same page.
