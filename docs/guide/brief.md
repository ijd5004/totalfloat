# Get a digest of an update

`brief` gives one short digest of an update against the previous one. It is what to read first when a new update arrives, and what a scheduled agent can run each month. Give the current update first.

```sh
totalfloat brief update-2.xer --previous update-1.xer
```

Each input can be an XER file or a [history point](history.md) such as `plant.tfdb@last-month`. Add `--baseline FILE` to measure the finish against an approved plan as well.

For each project the brief has seven sections, in this order:

1. **Finish:** the stored finish, its variance from the previous update, and its variance from the baseline when you give one. These are the figures [`variance`](diff.md#measure-against-a-baseline) reports.
2. **Why it moved:** the steps [`attribute`](attribute.md) reports that have edits: progress, then each kind of revision, with the total and the residual. It also counts the differences the edits couldn't express.
3. **Milestones:** the milestones that slipped since the previous update, latest first, as `variance` measures them.
4. **Critical path:** how many activities joined and left it, as [`diff`](diff.md) counts them, then the lowest total float among unfinished work and how many activities have negative float, each beside the previous update's figure, as [`trend`](trend.md) reports them.
5. **Due and not done:** activities the previous update forecast to start or to finish before the current data date that haven't, as two counts. Work that should have started and finished by then and hasn't started is in both counts. The ones with the least total float are listed. Level of effort and WBS summary activities are left out.
6. **Worth a look:** the [checks](check.md) that fail now and passed in the previous update, and the changes `diff` flags.
7. **Next:** unfinished work whose start falls within 21 days of the data date, the rows the [look-ahead report](report.md) lists: how many activities, and how many of them are critical. Work already in progress counts.

Variances are the earlier date less the current one, in working hours, so a negative variance is later. Attribution steps give the movement itself, so a positive step is later.

Each list holds at most `--top` items, 5 by default. Every count is complete. The brief exits `0` whatever it finds.

```sh
totalfloat brief update-2.xer --previous update-1.xer --markdown
totalfloat brief update-2.xer --previous update-1.xer --json
```

JSON uses [`totalfloat.brief/1`](../schemas/brief-1.schema.json). Without a baseline, the JSON has no `baseline` fields and the text says no baseline was given.

## Brief a history

Give a store and leave out `--previous`. The current update is the checked-out branch's head, and the previous one is the point [`trend`](trend.md#read-a-branch) lists before it: the latest point with an earlier data date. If the store's projects don't share one previous point, give `--previous`. `--baseline` takes the name of a baseline in that store.

```sh
totalfloat history init update-1.xer -m "January update"
totalfloat history baseline update-1.tfdb contract
totalfloat edit update-1.tfdb --data-date "2026-01-20 08:00" -m "February update"
totalfloat brief update-1.tfdb --baseline contract
```

In MCP, call `brief` with `current` and `previous` handles from `open`, and an optional `baseline` handle. Or pass `store`, with `baseline` as a baseline's name. `top` sets the list length, and `format` `markdown` or `html` returns a document instead of JSON.
