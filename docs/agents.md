# Using TotalFloat from an agent

`totalfloat mcp` serves the Model Context Protocol over stdio, so any MCP client can open, schedule and question P6 schedules. It makes no network calls, and your agent is whichever one you already use ([ARCHITECTURE.md, Bring your own agent](ARCHITECTURE.md#bring-your-own-agent)).

All dates and floats come from the deterministic engine. An agent asks for them; it doesn't work them out.

## Connecting a client

Except for the Claude Desktop extension, install TotalFloat first ([Install](guide/install.md)). The one-command install puts `totalfloat` on your `PATH`; otherwise use its full path below.

### Claude Code

```sh
claude mcp add totalfloat -- totalfloat mcp
```

### Claude Desktop

On Windows, download [the TotalFloat extension](https://github.com/ijd5004/totalfloat/releases/latest/download/totalfloat-x86_64-pc-windows-msvc.mcpb), open it with Claude Desktop, and choose **Install**. It holds its own copy of TotalFloat. [Start here](guide/start-here.md#claude-desktop) has the steps.

#### Connect by hand

On a Mac, or to run a copy of TotalFloat you installed yourself, add it to Claude Desktop's settings file instead. Open **Settings**, choose **Developer**, then **Edit Config**. That opens `claude_desktop_config.json`, or the folder that holds it. On macOS it's `~/Library/Application Support/Claude/claude_desktop_config.json`. On Windows the folder depends on how Claude Desktop was installed, so use the one **Edit Config** opens. Add this, then quit Claude Desktop completely and open it again. On Windows, closing the window can leave it running, so choose **File**, then **Exit**, from the menu at the top left. If the file already holds settings, add the `mcpServers` part to them.

```json
{
  "mcpServers": {
    "totalfloat": {
      "command": "totalfloat",
      "args": ["mcp"]
    }
  }
}
```

On Windows, if Claude Desktop can't start `totalfloat`, give the full path to `totalfloat.exe`. The one-command install puts it in `%LOCALAPPDATA%\Programs\totalfloat`, and `(Get-Command totalfloat).Source` in PowerShell prints the path. JSON needs each backslash doubled:

```json
"command": "C:\\Users\\YOUR-NAME\\AppData\\Local\\Programs\\totalfloat\\totalfloat.exe"
```

### Codex

TotalFloat has a plugin for Codex, the CLI and the ChatGPT desktop app. The plugin runs the `totalfloat` you installed, so install TotalFloat first. This repository is its marketplace. In a terminal:

```sh
codex plugin marketplace add ijd5004/totalfloat
codex plugin add totalfloat@totalfloat
```

`codex plugin list` then shows `totalfloat@totalfloat` as installed and enabled. Start a new Codex session and ask about a schedule, giving the file's full path, such as "What's the finish date of /home/me/plant.xer?".

To update, run `codex plugin marketplace upgrade totalfloat`, then `codex plugin add totalfloat@totalfloat` again. To remove it:

```sh
codex plugin remove totalfloat@totalfloat
codex plugin marketplace remove totalfloat
```

### Antigravity

The same plugin works in Antigravity. It runs the `totalfloat` you installed, so install TotalFloat first. In a terminal:

```sh
agy plugin install https://github.com/ijd5004/totalfloat/tree/main/plugins/totalfloat
```

`agy plugin list` then shows `totalfloat` as enabled, with 1 MCP server. Start a new conversation and ask about a schedule, giving the file's full path.

To update, run the same `agy plugin install` command again. To remove it, run `agy plugin uninstall totalfloat`.

### T3 Code

These steps haven't been tested in T3 Code yet. T3 Code passes the MCP servers in its **Settings → Tools** on to every agent it runs, Claude and Codex among them. Install TotalFloat first. In **Settings → Tools**, add a server named `totalfloat` with the command `totalfloat` and the argument `mcp`. You can also add it to T3 Code's settings file, `~/.t3/userdata/settings.json` by default, under `mcpServers`:

```json
{
  "mcpServers": {
    "totalfloat": { "command": "totalfloat", "args": ["mcp"] }
  }
}
```

Agent sessions get it when they next start, so start a new thread and ask about a schedule.

To remove it, delete the server in **Settings → Tools**.

### If the agent can't find TotalFloat

An app that was open when you installed TotalFloat may not find the new `totalfloat` until you quit it and open it again: it keeps the `PATH` it started with. On Windows, if it still can't, give the full path to `totalfloat.exe` in place of `totalfloat`, as under [Connect by hand](#connect-by-hand).

### Other clients

Point the client at the command `totalfloat mcp` with the stdio transport. It takes no arguments. On a computer with no browser, set the environment variable `TOTALFLOAT_NO_BROWSER` to any value, and `open_app` gives the sign-in link in its answer instead of opening a browser.

## Tools

Open a file first. The handle saves re-sending a large file, and it lasts until `close` or the end of the session.

On Windows, tools take Windows paths. In JSON each backslash is doubled, as in `"C:\\data\\plant.xer"`, and forward slashes work too: `"C:/data/plant.xer"`.

| Tool | What it does |
|---|---|
| `open` | Opens an XER, or a history store (`plant.tfdb`, or `plant.tfdb@NAME` for any branch, baseline or changeset), and returns a handle, with each project's activity count, data date and stored finish |
| `inspect` | Export version, encoding, projects with status counts and finish, tables, calendars, activity codes, resources and anything that couldn't be mapped, as [`totalfloat.inspect/1`](schemas/inspect-1.schema.json) |
| `import` | Converts an MS Project XML file to a new XER and reports what didn't translate, as [`totalfloat.import/1`](schemas/import-1.schema.json) |
| `new` | Starts a new schedule in a new file and returns a handle |
| `edit` | Changes the schedule, recalculates and reports the impact. `dry_run` looks without keeping it |
| `global_change` | Makes one change to each activity a filter finds: `filter` takes `query`'s filters other than `any`, and `set` lists the changes, such as `duration+=2d`, `calendar=NAME` or an expression. A duration change skips milestones, level of effort and WBS summaries. The changes then behave as `edit`'s do |
| `apply_text` | Makes the schedule match [schedule text](guide/text.md): get the text with `export` `format` `tfs`, change it, and apply it. The difference becomes edits that behave as `edit`'s do. Activities and links the text leaves out are refused unless `missing` is `keep` or `delete` |
| `calendar` | What a calendar works: hours, the week, exception dates, and each day in a range, as [`totalfloat.calendar/1`](schemas/calendar-1.schema.json) |
| `schedule` | Calculates dates, float and the critical path, and keeps the results on the handle. Stops before changing anything if a project can't be calculated |
| `query` | Finds activities by filter, or follows `preds`, `succs` and `driving_path_to` |
| `explain` | Walks a date, or total float, back to its origin |
| `check` | Runs the DCMA 14-point assessment and seven more checks, listing up to 50 offenders each. `format` `markdown` or `html` returns the report as a document instead of JSON |
| `report` | Writes a report from a template, `look-ahead`, `critical-path`, or the TOML given in `text`: activities filtered, grouped, sorted and totalled, as Markdown unless `format` is `csv` or `html` |
| `usage` | A resource's units per week or month, actual and remaining, against its limit. `level` spreads remaining units over the leveled dates |
| `risk` | Monte Carlo schedule risk from three-point estimates in `inputs`: the finish's P5 to P95, the chance of a `target`, milestones' P50 and P80, the activities most often critical and the durations that move the finish most |
| `diff` | Compares two handles, usually consecutive updates. `counts` is complete, and each list keeps 100 items. `commands` `true` returns the edits that turn the earlier update into the later one, and the differences they can't carry |
| `attribute` | Measures what moved the finish and chosen milestones: between two open updates (`from` and `to`), for an edit set on one handle (`handle` and `edits`, with each edit withheld and alone), or for each recorded changeset in a history store (`by_change`). Positive working hours are later. `format` `markdown` or `html` returns a document instead of JSON |
| `brief` | One digest of an update against the previous one: the finish and why it moved, slipped milestones, critical path and float, work due and not done, newly failing checks, flagged changes, and the next 21 days. Lists keep 5 items unless `top` says otherwise, and counts are complete |
| `trend` | Reports stored finishes, milestones, progress and float across open handles or a history branch |
| `variance` | Measures a handle against a baseline handle: the finish and milestone variance, the largest slips and float losses, and critical path changes. `format` `markdown` or `html` returns the report as a document instead of JSON |
| `portfolio_show` | The EPS of a [portfolio file](guide/portfolio.md) and each project in it, with dates, counts and costs rolled up the tree |
| `portfolio_capacity` | Each resource's and role's demand across a portfolio's projects by week or month, against what it can supply |
| `export` | Writes the handle's file to a new path. An existing file is never replaced |
| `close` | Ends a handle. Results that weren't exported are lost |
| `open_app` | Opens [the local app](guide/serve.md) in the person's browser on an XER file or a history store, for the person to see the schedule's table and Gantt chart. See [Showing the schedule](#showing-the-schedule) |

`query` always reports the `total` and returns a page: 50 rows by default, at most 200. Use `offset` for more, and `columns` to keep rows small. An unknown argument is an error, so a misspelled filter can't return everything.

`explain` keeps 20 steps from each end of a chain, and `total_steps` says how long it was. Use `query` with `driving_path_to` to page through the rest.

`schedule`, `explain` and `usage` take `level`, `resource_limited` or `time_limited`, to level resources by [TF-043](rules/TF-043-resource-leveling.md), as `--level` does on the command line. `schedule` then adds each project's `leveled` report, summarized: the delayed activities with their leveled dates, level float, leveled late dates, resource-aware float (`resource_aware_float_hours`), and whether each is on the resource critical path (`on_resource_critical_path`) and critical after leveling (`leveled_critical`); the first 25 activities of the `resource_critical_path`, in start order, with `critical` counting the activities critical after leveling; the first 25 `resource_links`, each with `predecessor`, `successor`, `resource`, `day`, `lag_hours`, `found_by` (`placement` or `float_check`) and `driving`; and the first 25 resource-days still over a limit and calendar warnings. `resource_critical_path_total`, `resource_links_total`, `overloads_total` and `calendar_warnings_total` count them all. The handle keeps the plain dates. `explain` with `level` explains the leveled start and finish and the leveled late start and finish, with the work that handed a resource on (`handed_on_by`), resource links and float-check bounds as causes, and gives `resource_aware_float_hours`, `on_resource_critical_path` and `leveled_critical`; `field` picks one of `leveled_start`, `leveled_finish`, `leveled_late_start` or `leveled_late_finish`. `usage` with `level` spreads remaining units over the leveled dates. Resource-aware float and the resource critical path are explained in [Level resources](guide/leveling.md#resource-aware-float-and-the-resource-critical-path).

Values come from the file until you call `schedule`, then from the calculation. The source file never changes.

A call that fails returns a result marked as an error, holding a `totalfloat.error/1` document with a `code`, a `message` and a `hint` on what to try next. Arguments that don't fit a tool's schema, such as a status that doesn't exist, are also errors, but carry a plain message from the MCP library instead.

## History stores

A [history store](guide/history.md) records each change with who made it, why and when. `edit`, `global_change` and `apply_text` on a handle opened at a branch of a store (`plant.tfdb` or `plant.tfdb@BRANCH`) record their change on that branch, as the agent's, and need a `reason` unless `dry_run`. `propose` records it as a proposal for a person to accept or reject instead. A handle opened at a baseline, proposal or changeset is read-only. Each `history` command is a tool too:

| Tool | What it does |
|---|---|
| `history_init` | Starts a history for an XER file, in a store beside it on branch `main`. Needs a `reason` |
| `history_log` | The changesets, newest first: who (agent or person), when, what and why. `all` includes proposals and rejected ones |
| `history_show` | One changeset in full: its commands, impact, reviews and who made it |
| `history_diff` | What changed between two points, with the changesets between them. `limit` caps each kind of difference per project, `0` for every one |
| `history_branch` | Creates, switches, lists or deletes branches for what-ifs (`action`) |
| `history_baseline` | Creates, lists or deletes baselines, named points that never move (`action`) |
| `history_merge` | Merges a branch into the checked-out one by replaying its edits, or moves the branch forward if it hasn't moved since the other started, or refuses with every conflict listed. Needs a `reason` unless `dry_run`, which looks first |
| `history_revert` | Takes a changeset back out as a new changeset; without `at`, undoes the latest. Needs a `reason` |
| `history_proposals` | Proposals waiting for review, with who made each and how far each finish would move |
| `history_review` | Accepts or rejects a proposal (`decision`). Only for a decision the person has made; an agent can't accept its own proposal, and a rejection needs a `reason` |
| `history_import` | Brings a new P6 export in as the next point on the checked-out branch. Needs a `reason`; `force` takes a file that shares no project |
| `history_export` | Writes a point in history as a new XER file, byte for byte |
| `history_verify` | Checks the store against its hashes, and with `replay` that each recorded edit replays to the file recorded |

## Showing the schedule

`open_app` with `{"path": "C:\\Schedules\\plant.tfdb"}` starts the [local app](guide/serve.md) inside the running `totalfloat mcp` and opens the default browser on it. It takes the same paths as `open`, and refuses one it can't read with the same error code.

- An XER file is shown read-only. To edit it in the app, call `history_init` on it to make a history store, then `open_app` on the store.
- A store's branch can be edited in the app, and each edit is recorded in its history. An edit an agent records on the store through MCP appears in the open page within a second or so, without a reload.
- The app reads the file or store from disk. Edits kept only on a handle aren't in it: `export` them first, or record them on a store.
- Calling `open_app` on the same path again opens the browser on the app already running. A file that changed on disk since is read again, in a new app.
- The app stops when the client disconnects, such as when Claude Desktop closes.

The app has the same protections as `serve`: it listens on `127.0.0.1` only, at any free port, with a new sign-in secret each time it starts. The sign-in link works like a password, and an agent's chat goes to its provider, so the answer leaves the link out. If the browser can't be opened, the answer gives the link and says why, because the person needs it then.

The answer gives `opened`, `read_only`, `already_open`, `browser_opened`, `link` when the browser couldn't be opened, and `message`, a sentence to pass on to the person.

## Example: what drives the project finish?

1. `open` with `{"path": "/data/plant.xer"}` returns handle `s1`.
2. `schedule` with `{"handle": "s1"}` reports the finish and critical count.
3. `query` with `{"handle": "s1", "critical": true, "columns": ["code", "early_finish"]}` lists the critical activities. The one with the latest early finish sets the project finish.
4. `explain` with `{"handle": "s1", "activity": "A2", "field": "early_finish"}` walks that date back to its origin:

   ```text
   A2 early finish 2026-01-13 17:00: its early start and its duration
   A2 early start 2026-01-13 09:00: FS with 1h lag on the predecessor calendar from A1 early finish
   A1 early finish 2026-01-12 17:00: its early start and its duration
   A1 early start 2026-01-12 08:00: data date
   ```

5. `query` with `{"handle": "s1", "driving_path_to": "A2"}` gives every driving predecessor, including ties, nearest first.

## Limits

- Dates come from TotalFloat's own engine and can differ from the ones stored in a file; `schedule` lists where.
- Importing files written by `export` into other tools hasn't been verified.
- A project is refused, with a reason, if it lost rows in mapping or needs something the engine doesn't do, such as Actual Dates mode.
