# Explain why the finish moved

Use `attribute` to measure how progress and revisions changed the calculated finish between two updates. Give the earlier update first. Add `--milestone` for each Activity ID whose date you want to follow.

```sh
totalfloat attribute update-1.xer update-2.xer --milestone A2
```

Each input can be an XER file or a [history point](history.md) such as `plant.tfdb@last-month`. The command compares all paired projects. To select one, give its numeric ID from the earlier update with `--project`.

TotalFloat applies the edits in seven steps and calculates the finish after each one. It reports the date, the movement since the previous step, and the number of edits.

| Step | Edits |
| --- | --- |
| Progress | Actual dates, percent complete, remaining durations for started work, suspension, and the data date |
| Calendars | Calendar definitions |
| Activities | Added and deleted activities, their edits and links, and changes of activity type |
| Logic | Links between activities present in both updates |
| Durations | Durations of work still to start |
| Constraints | Constraints and expected finishes |
| Other | Remaining edits, including activity calendar assignments |

Positive hours mean a date moved later. Hours use the earlier project default calendar for the finish and the earlier activity calendar for a milestone. The step effects add up to the movement from the earlier calculation to the final replay. If a step fails, the error names it. See [TF-044](../rules/TF-044-attributing-finish-movement.md) for the calculation.

The report also compares the dates stored in both updates with the dates TotalFloat calculates. The residual is the movement from the final replay to the later calculated date. Review the `not_carried` list when interpreting a residual. It lists differences that [edit export](diff.md#export-replayable-edits) could not replay.

```sh
totalfloat attribute update-1.xer update-2.xer --milestone A2 --markdown
totalfloat attribute update-1.xer update-2.xer --json
```

JSON uses [`totalfloat.attribution/1`](../schemas/attribution-1.schema.json). A missing date or a movement that needs a missing calendar is `null`. A step with no edits reports zero hours.

In MCP, call `open` for each update and pass the handles to `attribute` as `from` and `to`. Supply `milestones` as a list of Activity IDs. The default response is JSON. Set `format` to `markdown` or `html` for a document.

## Find the subjects that moved a step

Add `--rank` to measure which activities and relationships moved the finish within each step. The command calculates the step again with one subject's edits withheld and compares its dates with the full step. Positive hours mean the subject made the date later. The report includes each requested milestone.

```sh
totalfloat attribute update-1.xer update-2.xer --milestone A2 --rank --top 5 --markdown
```

The report shows the step's movement beside its ranked effects. Effects can overlap. If two parallel driving paths each slip by 16 hours, either path can hold the new finish when the other is withheld. Each subject then shows zero hours and the step shows 16.

By default the command measures up to 500 subjects per step, starting with the least total float, and displays the 10 largest absolute effects on the finish. Set `--measure 0` to measure every subject, or use `--measure N` to set a different cap. The report counts subjects the cap left out. A refused withheld run appears with its error and an unavailable effect.

In MCP, set `rank` to true and use the optional `top` and `measure` fields.

## Preview an edit set

Give one schedule and an edits file to see what the batch would do. The edits file can be a list or a [command document](edit.md#what-you-can-change). The input can also be a history point. The preview leaves the schedule and history unchanged.

```sh
totalfloat attribute plant.xer --edits my-edits.json --milestone A2
```

The report has one step with the same before and after dates as `edit --dry-run`. A refused batch gives the edit command's error. Each ranked subject has its withheld effect and its effect when applied alone with any prerequisites. Both measurements use the original schedule's working calendars. The finish and selected milestones can move by different amounts.

To change the ranking limits for an edit set, pass `--rank` with `--top` or `--measure`. Use `--json` or `--markdown` for a structured report. In MCP, pass `handle` and the `edits` array in the same form as the edit tool. The handle stays as it was.

## Measure each recorded change

Choose two points in one history store and add `--by-change`. The command calculates each snapshot on the first-parent line from the earlier point to the later point. Omit the second point to use the checked-out branch's head.

```sh
totalfloat history init plant.xer -m "Starting schedule"
totalfloat history baseline plant.tfdb contract
totalfloat edit plant.tfdb --duration A1=12h -m "Revised activity duration"
totalfloat attribute plant.tfdb@contract plant.tfdb@main --by-change --milestone A2
```

Each step gives the changeset's ID, kind, author, author kind and reason. It measures the project and milestone movement from the preceding snapshot. Reverts and merges use the snapshots they recorded. An import also has a progress and revision breakdown, with any residual shown separately. If the replay stops, the report gives the refusal alongside the snapshot's movement.

The report uses one working calendar per project finish or milestone across the range. A missing project or milestone date leaves the movement unavailable. To compare points on different lines of history, run the two-point comparison without `--by-change`.

In MCP, supply `store`, `from` and `by_change: true`. Set `to` to select the ending point or omit it for the current head.
