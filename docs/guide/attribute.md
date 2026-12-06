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
