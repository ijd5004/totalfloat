# Changelog

## v0.6.0 (YYYY-MM-DD)

**Highlights**

- **Your currency comes across to Microsoft Project.** Exporting to MS Project XML keeps the schedule's own currency, such as euros or pounds, read from the XER file. Before, every export said US dollars.
- **Measure an update against its baseline.** `check --baseline` counts missed tasks and gives the baseline execution index, the current execution index and the total float consumption index, beside DCMA checks 11 and 14. The baseline can be an XER file, a history point or an MS Project XML file.
- **See what each critical activity costs the finish.** Critical path drag gives, for each activity on the longest path, how many working hours its remaining work adds to the project's finish.
- **Open the app without a file.** `totalfloat serve` starts on an empty app, and its Menu opens a schedule from your computer, a built-in sample, or one of the last 10 files you opened.
- **Ask Claude to show your schedule.** With the Claude Desktop extension, Claude opens the schedule's table and Gantt chart in your browser. Codex and Antigravity get a plugin that runs your installed TotalFloat.
- **A new look that doesn't rely on red alone.** The app has new colors in light and dark. Critical work is solid red with a dark edge, so it stands out in print and for color-blind readers too.

Also: large schedules built from text are about ten times faster, an edit in the app shows in about 2 seconds, lags stored as a fraction of a minute no longer stop a project from calculating, and more than 30 fixes, listed below.

**Changes to the JSON contracts**

- `rows-1`, the app's `GET /api/1/rows`, now has `drives_finish`: whether each activity is on the driving path to its project's finish. The v0.5.1 schema allows no extra fields, so a client that validates the app's rows strictly against it will reject the new answers until it updates the schema or ignores unknown fields.
- `fields-1`, the app's `GET /api/1/fields`, now has `notebook_topics`, the file's notebook topics. New answers pass the v0.5.1 schema; a v0.5.1 answer fails the new one, because the field is missing.
- `trend-1` (`trend --json`, the MCP `trend` tool and `GET /api/1/trend`) now has `achieved` on each milestone reading. New output passes the v0.5.1 schema; v0.5.1 output fails the new one, because the field is missing.
- `edit-request-1`, the body of `POST /api/1/edit`, now says `head` is required and a string. This is a correction: both v0.5.1 and v0.6.0 refuse an edit with no `head` or with `head` null, so no request that used to work is affected.

### Added

- `check --baseline` (and `baseline` on the MCP `check` tool) measures DCMA checks 11 and 14, missed tasks and the baseline execution index, against an earlier update, the approved plan or a history point. See [Against a baseline](docs/guide/check.md#against-a-baseline).
- `check` has two more checks from PASEG: the current execution index (`current-execution-index`), the share of what the previous update forecast to finish that did finish, with `--baseline`; and the total float consumption index (`total-float-consumption-index`), which compares float used with time passed to the required finish and predicts the float and date at the finish; it passes or fails only with `--baseline`, so a plain `check` exits as before. See [Against a baseline](docs/guide/check.md#against-a-baseline).
- `query --columns drag_hours` gives each activity's critical path drag: what its remaining work adds to the project's finish, in working hours on its calendar. `explain --field total_float` gives it for an activity on the longest path, as `drag_hours` in JSON. The MCP `query` and `explain` tools give it too ([TF-046](docs/rules/TF-046-critical-path-drag.md)).
- On Windows, right-click `totalfloat.exe` and choose **Properties** → **Details** to see the product name, version, description and license.
- The MCP tool `open_app` opens the local app in the person's browser on an XER file or a history store. With the Claude Desktop extension, asking Claude to show a schedule now opens its table and Gantt chart, with no second install. A file is shown read-only, and a store's branch can be edited. The app stops when the client disconnects. See [Showing the schedule](docs/agents.md#showing-the-schedule).
- Each milestone reading in `trend --json`, the MCP `trend` tool and the app's `/api/1/trend` has `achieved`: true when the milestone is completed or has an actual finish, or is a start milestone with an actual start ([totalfloat.trend/1](docs/schemas/trend-1.schema.json)).
- `export --to msproject` writes the schedule's currency as `CurrencyCode`: the one an XER file's header names, or the `CurrencyCode` of an imported MS Project XML file, which `import` also names in the XER file it writes. An XER header's three-letter currency is used even where the file has no `CURRTYPE` row for it, and a header name that isn't three letters takes its `CURRTYPE` row's `curr_type` where that is three letters ([TF-003](docs/rules/TF-003-msproject-xml-assignments.md)). A schedule with no currency still gets `USD`, with a note when it has costs; `import` gives the same note for an MS Project XML file with costs and no currency, and says when its `CurrencyCode` isn't three letters. Before, every export wrote `USD`.
- `query --id N` finds the one activity whose `task_id` is N, in whichever project holds it. It's `id=N` for the app's `/api/1/query` and for the MCP `query` tool. The inspector now asks for an activity's details this way. Before, it asked for every activity whose code or name held the Activity ID.
- A plugin for Codex and Antigravity runs the `totalfloat` you installed: `codex plugin marketplace add ijd5004/totalfloat`, then `codex plugin add totalfloat@totalfloat`, or `agy plugin install https://github.com/ijd5004/totalfloat/tree/main/plugins/totalfloat`. T3 Code passes TotalFloat on to its agents once it's added in **Settings → Tools**, which hasn't been tested yet. See [Using TotalFloat from an agent](docs/agents.md#codex).
- The app's inspector shows each resource's remaining and budgeted units, and the roles it fills. A role with no resource has its own row, with its units and an ×; a role a resource fills has none, since unassigning a role takes off only an assignment with no resource. The new `/api/1/assignments` gives an activity's assignments with their units ([totalfloat.assignments/1](docs/schemas/assignments-1.schema.json)).
- `totalfloat serve`'s reads of what it shows, such as `/api/1/summary` and `/api/1/rows`, name the view they came from in the `x-totalfloat-view` header. A read that sends that number back as `?view=` is refused with `view-moved` (409) once the server shows another view, so the app's table, links and summary come from one calculation. If the view moves under three loads in a row, the next reads whatever is shown, and the app loads again for the live feed's next notice.
- The app's inspector suggests the file's notebook topics in the Notes section's topic box, less the ones the activity already has a note under. `/api/1/fields` lists them as `notebook_topics` ([totalfloat.fields/1](docs/schemas/fields-1.schema.json)).
- `totalfloat serve` with no file opens the app with nothing in it, and the commands that need a schedule disabled. In the Menu's File section, **Open a schedule…** shows an XER or MS Project XML file picked in the browser, and **Open the sample** shows a built-in schedule, both read-only. A box floating over the empty app opens a file too; it can be closed, and stays closed in that browser tab. See [Starting without a file](docs/guide/serve.md#starting-without-a-file).
- The Menu's **Opened lately** lists the last 10 files and stores `serve` opened, files picked in the browser included, and opens one with a click: a file read-only, a history store taking changes. The list, and a copy of each file picked in the browser, are kept in TotalFloat's data folder, or in `TOTALFLOAT_DATA_DIR`. See [Starting without a file](docs/guide/serve.md#starting-without-a-file).
- `query --baseline` and `check --baseline`, and `baseline` on the MCP `query` and `check` tools, take an MS Project XML file. It's read as `import` reads it, without calculating: each task's Activity ID is `A` and its `ID`, and its baseline finish is its `ActualFinish`, or else its `Finish`. See [Against a baseline](docs/guide/check.md#against-a-baseline). An MS Project XML baseline the reader refuses now reports `import-refused`, where any XML baseline used to report `not-an-xer`; the exit code is unchanged.

### Changed

- `import` of a text schedule, and `new` or `edit` with `--edits`, no longer search every activity by its code for each added activity's report line, or for each resource assigned after a run of added activities and links. A text schedule of 100,000 activities now builds in about 19 seconds, where it took about 3.5 minutes, and gives the same file. See [Building from text](docs/PERFORMANCE.md#building-from-text).
- A recorded edit in the app shows sooner. On the 50,000-activity bench, an edit that moves every activity is recorded and shown in about 1.8 to 2.2 s, down from 2.7 to 3.0 s: the server writes the edit and its results into the file in one pass, reads the file back while it is stored, and the page loads the new view once.
- A lag an XER file stores as a fraction of a minute, such as `2.64` hours, is read as the nearest whole minute, 158, and its project is calculated. Before, the relationship was left out and the project refused. `check`, `query` and `export` warn about each one on standard error, and `schedule` warns about each one, with its relationship, the value as written and the minutes used, in `rounded_lags` ([totalfloat.schedule/1](docs/schemas/schedule-1.schema.json)), and a written file keeps the value as it was ([TF-012](docs/rules/TF-012-xer-hours-and-whole-minutes.md)).
- The app and the docs site have new colors, in light and dark. Green is the accent, for buttons, links and checkboxes. What drives a date is bright gold, and in the light theme its outlines and lines have a thin dark edge. Caution is plum. Selection and focus are neutral, in place of blue. The Gantt's data date is a dashed line in the text color.
- Critical work no longer rests on red alone. Its bars and milestones are solid red with an ink edge, in the Gantt and in print, and a brighter red in the light theme than red text uses, and critical boxes in the network have a double outline. Errors start with the word "Error". Work done is a thinner bar than work left.
- The critical path test, check 12, calculates the delayed schedule through the forward pass only, since the network finish it compares comes from that pass. An edit preview in the app shows in about 0.47 s on the 50,000-activity bench, down from about 0.65 s. Where a pass after the forward pass would fail, the check now gives a result where it said `n/a`; no corpus file has such a case.

### Fixed

- In the Gantt, a relationship line into or out of a milestone ends at the diamond's tip. Before, it ran to the diamond's centre, and a driving path's gold line covered part of the diamond.
- The app's live feed announces only a view newer than the last one it announced. Before, if opening a schedule from the Menu was slow, it could announce the previous schedule again.
- `query --columns drag_hours` works out drag only for the projects of the rows on the page that `--limit` and `--offset` give. Before, it worked out drag for every matching activity's project, so a project the engine refuses failed a page that held none of its rows.
- `risk --inputs` with a `udfs` field that isn't in the file reports that field only, and no longer adds "no activity has values in the named fields". With other problems, a calendar the engine refuses is listed with what to fix.
- A calendar the engine refuses is named as the engine picks it: each activity's calendar as the engine gives it, the project's lag calendar only for a relationship the engine keeps (so not with `--ignore-external` and only links to other projects), and another project's activity by its project and activity.
- The app takes a finished load that shows the branch and head an edit recorded, where it loaded again, and meets no live feed notice with a load read after the view moved under three tries.
- `import` refuses an MS Project XML file in which two tasks, two resources or two calendars share a UID, and names the UID. Before, the last one silently replaced the others.
- `import` of a text schedule, and `new` or `edit` with `--edits`, no longer search the whole project for duplicate links and loops for each link they add. A text schedule of 20,000 activities now builds in about 5 seconds, where it took about 6 minutes. See [Building from text](docs/PERFORMANCE.md#building-from-text).
- `import` refuses an MS Project XML file whose whole-number or yes-or-no fields hold text that can't be read, and names the element and its text: a task's `ConstraintType`, `OutlineLevel`, `CalendarUID`, `DurationFormat`, `Milestone`, `Summary` or `UID`; a link's `PredecessorUID` or `LagFormat`; the project's `MinutesPerDay` or `CalendarUID`; a calendar's `UID` or `BaseCalendarUID`; a week day's `DayType` or `DayWorking`; an exception's `DayWorking` or `Occurrences`; a resource's `UID`, `Type` or `CalendarUID`; and an assignment's `TaskUID` or `ResourceUID`. Before, each was read as its default, so an unreadable `ConstraintType` dropped the constraint and moved the dates without a word. A yes or no written `true` or `false` now reads as one, as do a task's `Active` and `IsNull` and the project's `ScheduleFromStart`, which are refused when unreadable too.
- When a calendar has no working time in its week, or a shift that ends before it starts or overlaps another, `schedule`, `explain` and the other commands that calculate name the calendar, such as `calendar "Weekdays": the recurring workweek contains no work`, with a hint on what to fix ([TF-013](docs/rules/TF-013-work-time-on-a-calendar.md) item 9). Before, the message didn't say which calendar.
- When `edit` refuses a pair of constraints (`constraints-clash`), the hint names the kinds as the CLI spells them, such as `mandatory-start`, and gives the one reason that applies, with what to do. Before, it gave Rust names such as `MandatoryStart` and an either/or with one false half.
- `export --to tfs` writes one resource, or one role, for each short name, ignoring case, and notes the others. It names the first in their place on assignments and parent lines, and gives an activity's resource or role once, with the units of each assignment. Before, two resources or roles with the same short name, or a resource assigned twice to one activity, gave text that `import` and `edit --apply` refused.
- `schedule`, `explain`, `query --driving-path-to`, `risk` and `attribute` name a loop through relationships by its activities' Activity IDs, such as `relationships make a loop: A1010 -> A1020 -> A1030 -> A1010`, with a hint to remove or reverse one of them. Before, the message listed internal task IDs, such as `ActivityId(1)`, and the hint suggested scheduling another project.
- `new --edits`, `edit --edits` and `risk --inputs` read a JSON file saved with a UTF-8 byte-order mark, as Windows PowerShell 5 and some editors save one. Before, they refused it with "expected value at line 1 column 1".
- When `schedule` refuses a project, the hint names the way on: `--ignore-external` for a link to a project the file doesn't hold, and `--project` when the file has other projects. Before, it always suggested scheduling another project in the file, even in a file with only one.
- An XER `TASK` row with a negative `target_drtn_hr_cnt` or `remain_drtn_hr_cnt` is left out, and its project is refused with the row and value named ([TF-012](docs/rules/TF-012-xer-hours-and-whole-minutes.md) item 8). Before, a negative original duration was read without a word, and a negative remaining duration was refused without naming the activity.
- `import` refuses an MS Project XML file with a link `Type` other than 0 to 3, a `LinkLag` that isn't a number, or an assignment's `Units` that is `NaN` or negative, and names the element and its text. Before, such a link became finish-to-start with no lag, and such units became none or negative units an hour. `export --to msproject` leaves out negative units an hour with a note, so the file it writes reads back.
- `explain --level`, and the app's **Why** panel under leveling, give the leveled date that a link to another project read, when that project is leveled with this one, such as `SYN1: A1 leveled finish 2026-01-09 17:00: as project SYN1, leveled with this one, gives it`. Before, the step said the other project's file doesn't record the date.
- The app's **Drives the finish** tag, and `drives_finish` in `/api/1/rows`, show the longest path TotalFloat calculated for an XER exported without `TASK.driving_path_flag`. Before, no activity of such a file had the tag.
- The app's **Trend** view ends an achieved milestone's line at the update where it was achieved, with a filled dot, as `trend --html` does. Before, the line ran on across every later update.

## v0.5.1

### Added

- An extension for Claude Desktop on Windows, `totalfloat-x86_64-pc-windows-msvc.mcpb`. Open the file with Claude Desktop, signed in, and it offers to install it. It holds its own copy of TotalFloat, so it needs no other install and no settings file. TotalFloat isn't signed or listed by Anthropic yet, so Claude Desktop may warn about it.

### Changed

- The app's **Trend** view gives lowest float in days when the app shows days, and in hours when it shows hours or the project's activities work different day lengths. Before, it always gave hours.
- **Why the finish moved** names its unit, such as "7 working days later". The line above it gives the same movement in calendar days, so the two could look like different movements.
- The Projects panel's capacity chart has a value axis, the resource's limit as a dashed line, a legend, and a table of each period's demand and limit.

### Fixed

- When a link to another project and a link inside the project set the same date, the one with the lower relationship ID is named as the cause, as [the rule](docs/rules/TF-030-links-to-other-projects.md) says. Before, the link inside the project was always named. No dates change.
- `history merge` prints its message and hint once when it can't replay a changeset that a later TotalFloat recorded. It printed both twice.
- The Resources view opens on the first resource that has work, where it could open on an empty parent resource.
- The tooltip shown while dragging in the Gantt stays whole when the Gantt is narrow and the inspector is open.
- The toolbar's controls take a second row in a window narrower than 1,024 pixels, where they drew over each other.

## v0.5.0

The second release, after v0.1.0. There was no v0.2.0, v0.3.0 or v0.4.0.

### Added

**History and comparing updates**

- `attribute FROM TO` explains why the finish moved between two updates. It separates progress from each kind of revision, replays them as steps, and gives each step's effect on the calculated finish and on the milestones named with `--milestone`, with any residual and the differences it couldn't carry. `FROM` and `TO` are XER files or history points. Text, `--markdown` and `--json`. See [Explain why the finish moved](docs/guide/attribute.md) and the rule, [TF-044](docs/rules/TF-044-attributing-finish-movement.md).
- `attribute --rank` ranks the activities and relationships inside each step by how far the finish moves when each is withheld. `--top` sets how many are listed.
- `attribute FILE --edits EDITS` previews a set of edits as one step, with each ranked activity's and relationship's effect withheld and alone. The file is left unchanged.
- `attribute STORE@FROM STORE@TO --by-change` measures how far each recorded change moved the finish along a history's first-parent line, with who made it and why.
- `trend` reports the stored finish, milestones (`--milestone`), progress, critical work and float (`--near-critical`) across a series of XER updates or a history branch, as text, `--markdown`, `--csv` or `--json`. `--html -o trend.html` writes a standalone page with a chart of the forecast finish and milestones over the updates. See [Follow a schedule across updates](docs/guide/trend.md).
- `brief CURRENT --previous PREVIOUS` gives one short digest of an update for each project: the finish and its variance, from `--baseline` too when given; the steps that moved it; slipped milestones; the critical path and float; work due and not done; checks that newly fail and changes `diff` flags; and work starting in the next 21 days. Given a history store, it finds the previous update itself. Text, `--markdown` and `--json`. See [Get a digest of an update](docs/guide/brief.md).
- `diff --commands` writes the edits between two updates as an edit document that `edit --edits` replays, with the new data date. It carries calendar changes: work-week days, holidays and other exceptions, hours per day, week, month and year, a new project calendar, and a holiday added to a base calendar. `not_carried` lists what it can't carry. See [Export replayable edits](docs/guide/diff.md#export-replayable-edits).

**Resource leveling and resource-aware float**

- `schedule --level` levels resources by TotalFloat's own rule, [TF-043](docs/rules/TF-043-resource-leveling.md): work that hasn't started waits until every resource it uses has room for it. The report gives the leveled finish beside the plain CPM finish, the activities leveling delayed, the resource-days still over a limit with why their work stayed there, and calendar warnings for work that skips days a resource's calendar doesn't work. The text lists the first ten of each, and `--json` lists them all, with every activity's leveled start, leveled finish and level float. Projects opened together are leveled as one network, sharing their resources. A project leveling can't place is refused with `leveling-refused`, naming the activity, the resource and the day. `-o` writes the plain CPM dates. See [Level resources](docs/guide/leveling.md).
- `schedule --level time-limited` keeps each activity within its float where it can, and lets it go over a limit once it reaches its late start. When its predecessors' leveled dates push an activity past its late start, it starts where they put it. The report lists the days over a limit.
- Resource-aware float and the resource critical path. After leveling, each crew hand-off that holds back a start becomes a resource link, and resource-aware float counts those links. The resource critical path is the chain of logic and hand-offs that sets the leveled finish. `schedule --level` lists the path and how many activities are critical after leveling, and `--json` gives each activity's leveled late dates and resource-aware float, and each resource link. See [Resource-aware float and the resource critical path](docs/guide/leveling.md#resource-aware-float-and-the-resource-critical-path).
- `explain --level` says why leveling set an activity's dates: the resource that had no room, the first day it had none, the work using it then, and the work that handed it on. It goes on to the leveled late dates, resource-aware float and whether the activity is on the resource critical path. `--field` takes `leveled_start`, `leveled_finish`, `leveled_late_start` and `leveled_late_finish`. See [Find out why a date is what it is](docs/guide/explain.md).
- `query --usage RESOURCE --level` spreads a resource's remaining units over the leveled dates, to check a leveled result against its limit. See [Find activities](docs/guide/query.md).
- `schedule --log --level` records the leveling in the log: the leveling chosen, the leveled finish, and the number of activities delayed, resource-days still over a limit and calendar warnings.
- `check` has a seventh further check, "Work on days its resources don't work" (`resource-calendar-days`). It lists unfinished activities whose calendar works on a day one of their resources' calendars doesn't, such as a seven-day activity with a five-day crew, with or without leveling. See [Check schedule quality](docs/guide/check.md).

**Editing**

- `edit --delete-wbs CIV` deletes an empty WBS node, with its notes and field values. A node that still holds activities or nodes is refused, with how many. In the app, Delete on an empty WBS band deletes the node once you confirm, and Ctrl+Z puts it back. With `.tfs` text and `--delete-missing`, a node the text leaves out is deleted. See [Change a schedule](docs/guide/edit.md).

**The app**

- A **Trend** view (Alt+Shift+F) draws the milestone trend chart for the branch shown: the forecast finish, and each milestone added by Activity ID, against the data date of each update, with a table of every figure the chart draws. Clicking a point opens the History view's Compare between that update and the one before. A saved layout keeps the milestones. See [Schedule trend](docs/guide/serve.md#schedule-trend).
- **Why the finish moved** (Alt+W) under the History view's Compare shows `attribute`'s steps between the two points as a small Gantt chart on one date scale. Opening a step ranks the changes inside it, Alt+K ranks every step, and clicking a ranked change selects its activity.
- Leveling in the app. The toolbar's leveling picker levels the schedule shown, resource-limited or time-limited, and Alt+Shift+L turns resource-limited leveling on and off. The grid adds **Leveled start**, **Leveled finish**, **Level float** and **Resource-aware float** columns; the Gantt draws the leveled dates in purple under the plain ones; the inspector's **Leveled** tab says which resource held an activity back and who handed it on; the Resources view spreads usage over the leveled dates; and the status bar gives the leveled finish. See [Leveling](docs/guide/serve.md#leveling).
- With leveling on, the Gantt draws the resource critical path's leveled bars in magenta and, with logic lines on, each resource link between leveled bars. Hovering over a link names who hands which resource to whom, the day and the lag. The inspector lists an activity's resource-aware float and its hand-offs in and out.

**Agents through MCP**

- New MCP tools `attribute`, `trend` and `brief` give the same reports as the commands. `trend` and `brief` return a standalone HTML page with `format: "html"`. `diff` takes `commands: true` for the replayable edits. See [AI agents](docs/agents.md).
- The MCP `schedule`, `explain` and `usage` tools take `level`, set to `resource_limited` or `time_limited`. `schedule` adds a summarized leveled report for each project, with the delayed activities, resource-aware float, the resource critical path, resource links, and the first 25 resource-days over a limit and calendar warnings.
- [Work with an agent](docs/guide/agent-recipes.md) has three new recipes: why the finish moved this month, what needs attention this month, and what a set of changes does.

**Install and docs**

- A docs site at <https://ijd5004.github.io/totalfloat/>, with the user guide, the agent page, the calculation rules and the glossary, a search box, and download buttons for Windows and Linux.
- A [Start here](docs/guide/start-here.md) page for people who schedule projects and don't write code: what TotalFloat does, how to install it, and the first things to try with an AI agent, the local app or the command line.
- One-command install. On Windows, `irm https://raw.githubusercontent.com/ijd5004/totalfloat/main/install/install.ps1 | iex` in PowerShell; on Linux, `curl -fsSL https://raw.githubusercontent.com/ijd5004/totalfloat/main/install/install.sh | sh`. Each downloads a release, checks it against `SHA256SUMS`, and installs it; on Windows it also adds the program's folder to the user `Path`. Running it again upgrades. `TOTALFLOAT_VERSION` picks a release. The install guide has an Uninstall section.

### Changed

- Each release also publishes its archives under names without the version, `totalfloat-x86_64-pc-windows-msvc.zip` and `totalfloat-x86_64-unknown-linux-gnu.tar.gz`, so the docs site's download buttons always get the latest release.
- The docs site's front page starts with the one-line install commands.
- The install scripts end by pointing to the [Start here](https://ijd5004.github.io/totalfloat/guide/start-here.html) page.
- The Windows zip holds `totalfloat.exe`, `LICENSE` and `README.md` at its root. Explorer's **Extract All** puts them in one folder named after the zip, where the v0.1.0 zip gave a folder inside a folder of the same name.
- Layouts can hold the Trend view's milestones, as `"trend": {"milestones": [...]}`. TotalFloat v0.1.0 refuses a layout saved with them; layouts without them are unchanged.
- A history store with changesets that use the new `delete_wbs` edit can't be replayed by v0.1.0. From this release on, replaying a changeset recorded by a later TotalFloat, with edits this version can't read, is refused with `newer-changeset`, naming the version to upgrade to, where v0.1.0 called the store damaged.
- In the History view's Compare, the changed activities and links show each activity's name beside its ID.
- `schedule --json` has a published schema, [schedule-1](docs/schemas/schedule-1.schema.json).

### Fixed

- A schedule refused as an incomplete network now names the tasks and relationships left out, up to twenty, with the field that couldn't be read and its value as written, such as a lag of `2.64` hours that isn't a whole number of minutes. Before, it gave only counts.
- `explain` names "the latest finish of the projects open together" as the cause of a late date counted back from it, where it said "project finish" with another project's date.
- `edit` refuses a units percent below the share overtime has already made actual, with the lowest percent it accepts (`percent-below-overtime`). Before, it raised the units to that share and split the cost at the percent given.
- Summaries on the command line and in the app use the singular for a count of one: "1 activity", "1 resource", "1 EPS node".
- The app's History, Review, the status bar after Ctrl+Z, and the network views' link labels give durations and lags in days, following the **Hours or days** setting, where they gave hours.
- Ctrl+Enter in the inspector's empty Add predecessor or Add successor field applies the edits without marking the field as an error.
- Merging in the app with the message box left empty records the message the box shows, such as "Merge what-if", where it recorded a bare "merge".
- The Projects panel's capacity chart spreads demand over the calculated dates the panel shows, where it used the dates each file stored.
- The Resources view shows the usage of the resource in its box as soon as it opens, where it waited for **Show**.
- The Gantt's tooltips show all their lines when the Gantt is narrow and the inspector is open.
- `import` and `edit --from-sheet` refuse an `.xlsx` workbook whose cells are too far apart to read into memory. Before, such a file could crash the program. The packages that read spreadsheets and JSON are updated to versions without known security advisories.

## v0.1.0

The first release. TotalFloat is a single program that reads, schedules, checks, edits and writes Primavera P6 `.xer` files, as well as Microsoft Project XML files, from the command line or through an MCP server for AI agents. P6 doesn't need to be installed. Its calculation rules are its own, written down with their public sources. This release is for Linux (x86-64) and Windows (x86-64); a macOS build is coming soon.

### What it does

- **Reads and writes XER files losslessly.** A file read and written back is byte-identical, and an edit changes only the cells it touches.
- **Schedules.** `schedule` calculates dates, float and the critical path of a file's projects, honouring the scheduling settings it holds:
  - calendars;
  - constraints, with unstarted work held at the data date when a mandatory date falls before it;
  - the Retained Logic and Progress Override out-of-sequence modes;
  - level-of-effort and WBS-summary activities, and resource-dependent ones on a single resource calendar;
  - linked projects;
  - multiple float paths, numbered by TotalFloat's own rule, which `schedule --float-paths` also asks for in one run.
- **Explains dates.** For any date, it says which link, constraint or calendar set it.
- **Edits and builds schedules.** You can:
  - add, change and delete activities, links, constraints and assignments, and add resources;
  - give a resource a limit in units per hour, from the command line, JSON, MCP, spreadsheets or schedule text;
  - give a role a limit the same way, which `portfolio capacity` measures against;
  - spread an assignment's units evenly, by one of the file's resource curves, or by units typed per day, week or month;
  - book assignment and expense costs to cost accounts;
  - change many activities at once with expressions such as `remaining_duration=original_duration*0.5` or `constraint_date=early_start+5d`;
  - record progress and recalculate at a new data date, where a units percent splits the units of each labor and nonlabor assignment;
  - write timesheets of each team member's work for a period, and apply the hours and progress they fill in;
  - export a sheet, change it in a spreadsheet, and read the changes back with `edit --from-sheet`;
  - start a new schedule, or build one from a spreadsheet.
- **Checks quality.** It runs the DCMA 14-point assessment plus further checks, including P6's stored thresholds. `check --html` writes a page to send on.
- **Compares two updates.** It reports what changed, what moved and what's worth a look. `variance` also writes Markdown and an HTML page.
- **Moves schedules to and from Microsoft Project XML.** Files written by other software import with their tasks, links, resources and assignments. Exports are checked against Microsoft's published schema and read back through MPXJ.
- **Reports and portfolios.**
  - Report templates, resource usage, and costs by cost account.
  - Filters with "any of" groups, in `query`, MCP, saved filters and layouts.
  - An EPS view of several projects.
  - A Monte Carlo schedule risk analysis.
- **Keeps history.** It records changes, branches, proposals and merges, and keeps schedules as text in git.
- **Works with your agent.** `totalfloat mcp` serves the same reports to any MCP client. The core never calls a model and never phones home.
- **A local browser app, as a preview.** `totalfloat serve` shows a schedule in your browser, and the release binary has the app built in. Its views are Schedule (a grid, a Gantt chart and an inspector), Network, Resources, Risk and History, each with its own key, and a Menu button holds every action. In the app you can:
  - edit names, durations, calendars, constraints and actual dates by typing in the grid, with a Changes panel listing every edit waiting and what they do together;
  - build a schedule: add and delete activities, add, rename and move to WBS nodes, and add, change and remove relationships in the inspector or by drawing them on the Gantt;
  - see everything about the selected activity in the inspector, and why its dates are what they are, step by step;
  - show driving paths, logic lines and the whole project's activity network;
  - group by up to four levels, kept in layouts, and filter with "any of" groups;
  - see a resource's units per week or month against its limit, and change the limit;
  - see branches, merges, baselines and proposals as a graph in the History view;
  - run a Monte Carlo schedule risk analysis.

  The [serve guide](docs/guide/serve.md) says who can reach the app and which keys do what. Deleting a WBS node, and editing an activity's codes, notes and resources in the inspector, aren't in the app yet.

### How far to trust it

- **Confirm dates before you commit to them.** TotalFloat's dates can differ from the ones another scheduler stored in the same file; `schedule` lists where. The [limitations](docs/guide/limitations.md) say what isn't handled yet, and what TotalFloat refuses rather than guess.
- **Its rules are written down.** Each calculation rule written so far is in [docs/rules](docs/rules/README.md), with the sources it rests on.
- **Resource leveling isn't there yet.** Resources can have limits, and the Usage panel marks periods over them, but nothing levels.
- **XER is the stable format.** TotalFloat's own files (history stores, `.tfs` schedule text, layouts and saved filters) and its JSON output may change before 1.0.
- **Files pass XER Tools' integrity checks** ([record](docs/validation/xertools-2.2b.md)). Importing them into other tools hasn't been verified.
- **[What TotalFloat supports](docs/guide/supported.md)** lists its features by area, with what each doesn't do yet.

### Install

Download the Linux (x86-64) or Windows (x86-64) archive from the release, check it against `SHA256SUMS`, and put `totalfloat` on your `PATH`. The Windows build needs no Visual C++ Redistributable. On macOS, build from source for now; the source build passes the tests on all three. See the [install guide](docs/guide/install.md).

Oracle, Primavera and Primavera P6 are trademarks of Oracle and/or its affiliates. Microsoft and Microsoft Project are trademarks of the Microsoft group of companies. TotalFloat is an independent project and is not affiliated with or endorsed by Oracle or Microsoft.
