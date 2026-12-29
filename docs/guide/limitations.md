# Limitations

TotalFloat is an early release. Read this before you rely on it.

## How far to trust its dates

TotalFloat calculates schedules with its own engine, following the settings each file holds. Its results can differ from the dates another scheduler stored in the same file. Treat them as a strong starting point, and confirm dates in your scheduling tool of record before making commitments on them. `totalfloat schedule` lists where its dates differ from the ones stored in your file, so you can check your own schedules.

## What it doesn't do

- **Resource leveling** ([Level resources](leveling.md)) is a first version. It doesn't split an activity's work, and it doesn't smooth resources within a fixed finish date: `--level time-limited` goes over a limit instead. Level float is measured against the plain CPM late finish; resource-aware float sits beside it. Resource-aware float and the resource critical path depend on the leveled schedule TotalFloat produced: another leveling order would give other resource links and other float. Resource links are worked out on each run and aren't kept between updates, so an update can change the sequence; to hold one, add it as a relationship. Free float after leveling isn't given, and neither are alternative sequences or float that parallel activities share through a resource. On a large, busy schedule, working out resource-aware float can take about as long again as leveling itself. Role limits aren't checked, only the limits of the resources assigned. Demand from projects that aren't opened isn't counted, and a project linked to one that `--project` leaves out is refused. Leveled dates aren't written into files: `-o` writes the plain dates. A plain `schedule` run on a file another scheduler leveled shows differences that start at activities waiting on a shared resource, with no logic behind them. The leveled dates are TotalFloat's own, from [TF-043](../rules/TF-043-resource-leveling.md). They don't aim to match the dates another scheduler stored in a leveled file.
- **Resource-dependent work on several resource calendars.** An activity whose resources use different calendars is refused.
- **The Actual Dates out-of-sequence mode.** Retained Logic and Progress Override work; a project set to Actual Dates is refused.
- **Calendars that declare no working week.** Work on them isn't calculated.
- **Hours that aren't a whole number of minutes.** TotalFloat counts time in whole minutes. A lag the file stores as a fraction of a minute, such as `2.64` hours (158.4 minutes), is read as the nearest whole minute, and `schedule` warns about each one with its activities, the value as written and the minutes used. `check`, `query` and `export` give the same warning on standard error. Each such lag changes by at most half a minute; a successor's date can move further when the lag then ends on the other side of a break in its calendar, such as the end of a working day. A duration stored as a fraction of a minute can't be read, and its project isn't calculated; `schedule` and `export` name each row left out, with its activity and the value as written, so you can correct it in the program that made the file and export again ([TF-012](../rules/TF-012-xer-hours-and-whole-minutes.md)).
- **Level of effort and WBS summary** are calculated as spans, and how some links on them behave is a first version.
- **Baselines.** An XER export doesn't hold them, so missed tasks, the baseline execution index and the current execution index need `check --baseline` with an earlier XER or MS Project XML file or a history point, and say `n/a` without it. Check 8 still uses original duration, since there's no baseline duration.
- **Critical path drag** is measured on the logic without leveling, whatever leveling the project asks for. Each activity on the longest path takes one more calculation, so `drag_hours` can take a while on a large schedule. Drag cost isn't given.
- **Multiple float paths** follow TotalFloat's own [rule](../rules/TF-002-multiple-float-paths.md), so their numbers can differ from P6's.
- **MS Project XML** export writes the schedule's currency as `CurrencyCode`, and US dollars when the schedule names none or its name isn't a three-letter code, with a note when it has costs. `import` gives the same note when an MS Project XML file with costs names no currency. Amounts aren't converted between currencies. A material resource's work isn't carried in either direction, and links and assignments on summary tasks are left out with a note. A project title, name or resource initials longer than 512 characters is shortened to 512, with a note.
- **The browser app** is a preview. It adds activities, WBS nodes and links, deletes empty WBS nodes, and edits an activity's resources, codes, user-defined fields and notes in the inspector. An edited note loses its formatting. Editing gets slow on schedules of tens of thousands of activities.
- **The app an agent opens** (`open_app`) shows what is saved on disk: edits an agent keeps only on a handle aren't in it until exported. A `.xer` file is shown read-only, and the app stops when the agent's session ends.
- **The Claude Desktop extension** is for Windows only, and TotalFloat isn't signed yet. On other systems, [connect Claude Desktop by hand](../agents.md#connect-by-hand).
- **Exporting edits between updates.** The report lists changes that cannot be carried, including a calendar only in the earlier file, a dependent calendar with a changed local override or a difference left after inheritance, a global or resource calendar only in the later file, a changed calendar type, default flag or base, a cleared hours count, external links, activity IDs, resources, assignments, expenses, user-defined fields, notes and steps.
- **Schedule trends.** Trend uses stored results. Run `schedule` on a point to populate missing forecast dates and float. An HTML chart needs at least two points with data dates and forecasts in one series. The app's Trend view reads the same stored results, and a plain file shows as one point.
- **Update briefs.** A brief reads the stored finish, milestones, float and forecast dates, so run `schedule` on each update first. Its "Why it moved" section calculates both updates, as `attribute` does.
- **Finish attribution.** Attribution replays the [supported edits](diff.md#export-replayable-edits). It reports the omitted differences and the residual between the replayed finish and the calculated finish of the later update. Two-update attribution lists base-chain calendar changes in its omissions. It calculates each project separately, so an external relationship needs a usable date in the input. Edit sets use the edit command's preview scope. History attribution follows first parents. When an import's replay is refused, its snapshot movement remains available with the reason the breakdown failed. Ranked effects can overlap, and the report gives the number of subjects the measurement cap left out.

[What TotalFloat supports](supported.md) lists everything it does.

## What it refuses

Rather than guess, TotalFloat refuses a project when it lost rows reading the file, or when it needs something on the list above. The error says why. Other projects in the file can usually be scheduled alone.

## Not yet tested

- Files TotalFloat writes pass XER Tools' file-integrity checks ([record](../validation/xertools-2.2b.md)). Importing them into other tools hasn't been verified, so check an import before relying on it.

Please [open an issue](https://github.com/ijd5004/totalfloat/issues) if a result looks wrong.
