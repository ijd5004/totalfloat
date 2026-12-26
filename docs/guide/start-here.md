# Start here

This page is for people who plan and update project schedules and don't write code. It takes you from nothing to your first answers about a schedule, one step at a time.

## What TotalFloat does with your schedule

TotalFloat opens a Primavera P6 `.xer` file and calculates its dates, float and critical path with its own engine and its own [written rules](../rules/README.md). It tells you why any date is what it is, checks the schedule's quality, and compares one update with the next. It only reads your file: anything it writes goes to a new file, and the original never changes. You can use it by asking an AI agent, in a browser window, or by typing commands.

## Install

To use TotalFloat only through Claude Desktop on Windows, skip to [Claude Desktop](#claude-desktop): it installs from one file, with no commands.

For anything else, you type the install command into a terminal: a window where you type commands and the computer types its answers back. On Windows the terminal is called PowerShell.

**On Windows,** open Start, type `PowerShell`, and choose **Windows PowerShell**. Paste this line into the window and press Enter:

```powershell
irm https://raw.githubusercontent.com/ijd5004/totalfloat/main/install/install.ps1 | iex
```

**On Linux,** open a terminal, paste this line and press Enter:

```sh
curl -fsSL https://raw.githubusercontent.com/ijd5004/totalfloat/main/install/install.sh | sh
```

The command downloads the latest TotalFloat, checks that the download is intact, and installs it. On Windows it also adds TotalFloat's folder to your `Path`, the list of folders the terminal looks in for programs, so typing `totalfloat` works from any folder. On Linux it installs into `~/.local/bin`. If that folder isn't on your `PATH` yet, it prints a line that starts with `export PATH=`: add that line to the end of `~/.bashrc`, the file your terminal reads when it opens.

To check it worked, open a new terminal window and type:

```sh
totalfloat --version
```

It answers with a line such as `totalfloat 0.5.1`. To upgrade later, run the install command again. On a Mac, there's no ready-made download yet: see [Build from source](install.md#build-from-source). [Install](install.md) has the other ways to install, and how to uninstall.

## Three ways to use it

Pick the one that suits you. They all give the same dates, because they all use the same engine.

### With your AI agent

An AI agent such as Claude Desktop or Claude Code can call TotalFloat for you. You ask questions in plain words; the agent asks TotalFloat, and TotalFloat calculates the answers. The agent never works out dates itself.

#### Claude Desktop

On Windows, TotalFloat comes as an extension: one file that adds it to Claude Desktop. It has TotalFloat inside, so you can skip the install command above.

1. Open Claude Desktop and sign in. Until you do, it won't show the extension.
2. Download [TotalFloat for Claude Desktop](https://github.com/ijd5004/totalfloat/releases/latest/download/totalfloat-x86_64-pc-windows-msvc.mcpb).
3. Double-click the file in your Downloads folder. If Windows asks you to select an app, choose **Claude**, then **Just once**. Claude Desktop shows what the extension is.
4. Choose **Install**, then confirm.

If that doesn't work, open **Settings** in Claude Desktop, find **Extensions**, and drag the file onto that page.

TotalFloat isn't signed yet, so Claude Desktop may warn you about it. On a work computer, your company may have turned extensions off; your IT team can tell you.

To upgrade, download the file again and open it. An extension installed from a file doesn't update itself.

On a Mac, or to use the copy of TotalFloat you already installed, [connect Claude Desktop by hand](../agents.md#connect-by-hand). Use the extension or the connection by hand, so Claude doesn't get TotalFloat twice.

#### Codex, Antigravity and T3 Code

Codex and Antigravity add TotalFloat with a plugin, and T3 Code with one entry in its settings. Each runs the TotalFloat you installed with the command above, so install it first. [Using TotalFloat from an agent](../agents.md#codex) has the steps for each.

#### Claude Code

Install TotalFloat with the command above, then run this once in a terminal:

```sh
claude mcp add totalfloat -- totalfloat mcp
```

#### Ask about a schedule

Give the file's full path, such as `C:\Schedules\plant.xer` on Windows or `/home/you/schedules/plant.xer` on Linux. For example:

- "Open C:\Schedules\plant.xer and tell me what's in it: the projects, their data dates and how many activities each has."
- "Schedule it and tell me the project finish and which activities are critical."
- "Why does activity A2 finish when it does? Walk me back through the logic."
- "Run the schedule quality checks and list the three problems most worth fixing."
- "Compare C:\Schedules\update-1.xer with C:\Schedules\update-2.xer. What moved, and what's worth a look?"
- "Show me C:\Schedules\plant.xer." Claude opens the local app in your browser, with the schedule's table of activities and its Gantt chart. A `.xer` file is shown read-only. To make changes in the app, ask Claude to start a history for the file first, then to show you the history. The app closes when Claude Desktop closes.

[Using TotalFloat from an agent](../agents.md) lists everything an agent can ask TotalFloat to do, and other agents it works with.

### In the local app

The local app shows a schedule in your web browser, with a table of activities and a Gantt chart. It runs on your own computer, and nothing leaves it.

With Claude Desktop, ask Claude to show you the schedule, as above. To start it yourself, in a terminal, go to the folder that holds your schedule with `cd`, such as `cd Downloads`, then run:

```sh
totalfloat serve plant.xer
```

It calculates the schedule, then prints a link that starts with `http://127.0.0.1:`. Copy the link into your browser's address bar, or start the app with `totalfloat serve plant.xer --open` to have it open your browser for you. The link signs that browser in, so keep it to yourself. A `.xer` file opens read-only; [Open the local app](serve.md) shows how to start a history so you can make changes. When you're done, go back to the terminal and press Ctrl-C to stop the app.

### From the command line

You can also type commands and read the answers in the terminal. The examples use a file named `plant.xer`: use your own file's name instead. Go to the folder that holds it with `cd` first.

See what's in the file:

```sh
totalfloat inspect plant.xer
```

Calculate its dates, float and critical path:

```sh
totalfloat schedule plant.xer
```

```text
Project rel-fs-positive (1)
  data date: 2026-01-12 08:00
  finish: 2026-01-13 17:00 (was none)
  activities: 2, critical: 2, changed: 2, on dates or float: 2
  changed fields: early_finish 2, early_start 2, free_float 2, late_finish 2, late_start 2, longest_path 2, planned_finish 2, planned_start 2, remaining_early_finish 2, remaining_early_start 2, remaining_late_finish 2, remaining_late_start 2, total_float 2
  differences start at:
    A1 early_start: none to 2026-01-12 08:00
    A2 late_start: none to 2026-01-13 09:00
Nothing written; pass -o to write a new file
```

Find out why an activity finishes when it does, using its Activity ID:

```sh
totalfloat explain plant.xer A2 --field early_finish
```

```text
A2 early finish 2026-01-13 17:00: its early start and its duration
A2 early start 2026-01-13 09:00: FS with 1h lag on the predecessor calendar from A1 early finish
A1 early finish 2026-01-12 17:00: its early start and its duration
A1 early start 2026-01-12 08:00: data date
```

Read it from the top: the finish comes from the start, the start from a link to A1, and so on back to the data date.

## Where to go next

- [Limitations](limitations.md): read this before you rely on TotalFloat's dates.
- [The user guide](README.md): every command, with examples, such as [checking schedule quality](check.md) and [comparing two updates](diff.md).
- [Using TotalFloat from an agent](../agents.md): everything your agent can ask for.
- [What TotalFloat supports](supported.md).
