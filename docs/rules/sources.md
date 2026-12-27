# Rule sources

The bibliography that TotalFloat's rules cite ([ARCHITECTURE.md, Scheduling rules](../ARCHITECTURE.md#scheduling-rules)). Each source has one anchor; a rule's Sources section links to it and says what the source supports. Entries record where a source is, what it covers and the terms it's published under. They don't reproduce it: a rule is written in our own words, and a short quoted phrase with its citation is the most any entry or rule copies.

## Capability tags

Entries tag the capabilities they cover:

| Tag | Capability |
|---|---|
| `relationships` | Relationship types and lags |
| `constraints` | Date constraints |
| `calendars` | Calendars, work weeks and exceptions |
| `float` | Total and free float, critical activities and paths |
| `out-of-sequence` | Progress recorded out of logical sequence; data date and status date |
| `loe-summary` | Level-of-effort, WBS-summary and summary activities |
| `resource-leveling` | Scheduling under resource limits and smoothing demand within float |
| `resource-durations` | Durations set by resources: resource-dependent activities, duration and task types, effort-driven scheduling |
| `baselines` | Baselines |
| `earned-value` | Earned value |
| `file-format` | How a file format stores the data and the settings |

## Standards and literature

The first source class in [ARCHITECTURE.md, Scheduling rules](../ARCHITECTURE.md#scheduling-rules): public CPM standards, guidance, papers and textbooks. Each entry gives the citation, how to get it, and the capabilities it covers, each with a section or page reference and a one-line summary in our own words. The original entries were checked on 2026-11-16. Resource-leveling additions were checked on 2026-11-29; their access notes identify the edition and copy read. An access challenge is recorded where a URL could be opened but the document could not be fetched again. Only paraphrases and bibliographic facts are recorded here.

### Government and industry guidance

<a id="gao-sag"></a>
#### GAO Schedule Assessment Guide (GAO-16-89G)

U.S. Government Accountability Office. *GAO Schedule Assessment Guide: Best Practices for Project Schedules*. GAO-16-89G. Washington, DC, December 2015. 240 pp. <https://www.gao.gov/products/gao-16-89g>

- **Access:** free (a U.S. government work). Page numbers below are the guide's printed page numbers.
- **Resource-leveling access check (2026-11-29):** read pp. 57–61 and related passages in the [full report](https://www.gao.gov/assets/d1689G.pdf).
- **What it is:** ten best practices for building and assessing an integrated master schedule, used by GAO auditors across federal programs. Appendix VII compares it with DCMA, NDIA and other agency guidance.

| Capability | Where | Summary |
|---|---|---|
| `relationships` | Best Practice 2, pp. 28–30; "Lags and Leads", pp. 41–46 | Describes FS, SS and FF links; treats SF as a theoretical type that can usually be rewritten as FS logic (p. 29). A lag should stand for real waiting time, such as curing, and a lead (negative lag) lets a successor overlap its predecessor; using either to force dates is a misuse. |
| `constraints` | "Date Constraints", pp. 36–41; Appendix V, pp. 181–182 | Separates soft constraints (start or finish no earlier than) from hard ones (no later than, must start or finish on). Appendix V lists the standard constraint names from the DoD/UN/CEFACT XML schema, their common aliases, and whether each one acts on the forward pass, the backward pass or both. |
| `calendars` | Best Practice 4, "Calendars", pp. 66–68; Best Practice 6, pp. 81–82 | Activity and resource calendars set when work can happen, with holidays and shutdowns as exceptions; a software default calendar rarely has the right holidays. Several calendars in one network can give activities on one continuous driving path different total float (Figure 32). |
| `float` | Best Practice 7, "Definitions of Total Float and Free Float", pp. 92–93 | Total float is how far an activity can slip before the program finish slips; it goes negative when a finish constraint is earlier than logic allows, or after out-of-sequence progress. Free float is the part of total float usable before the next activity is delayed. Footnote 27 adds independent and interfering float; footnote 28 notes float is usually computed to the last activity in the file. Non-working time isn't float (p. 92). |
| `float` | Best Practice 6, pp. 75–89; Appendix IV, pp. 172–180 | The critical path is in theory the longest path from the status date to the forecast finish, but several calendars, out-of-sequence progress, date constraints and leveling can make total float misleading, so the activities with the least float may not be the ones driving the finish (p. 77). Also lists what breaks a valid critical path, such as constraints, lags and LOE activities. Appendix IV works a forward and backward pass by hand. |
| `out-of-sequence` | Best Practice 9, "Out-of-Sequence Logic", pp. 126–129 | Names two treatments: retained logic, where the rest of the started activity waits for its unfinished predecessor, and progress override, where it carries on as if that link weren't there. A worked example (Figures 45–47) shows the dates under each, and the guide asks for the logic to be repaired afterwards. |
| `loe-summary` | Best Practice 1, p. 15; "Summary Logic", pp. 34–35; Best Practice 6, pp. 79–86 | LOE work has no discrete output, should be marked as such, and should never drive the critical path; hammocks that take their dates from the work they span are preferred. Summary activities should take their dates from lower-level work and carry no links of their own. |
| `resource-durations` | Best Practice 3, pp. 49–56 | Duration estimates should be consistent with the effort and the resources assigned. |
| `resource-leveling` | Best Practice 3, pp. 57–61; checklist, p. 62 | Adjust starts or assignments to availability; first delay activities with most free float and fewest resources. The finish may slip when float is exhausted. Use detailed, supported resource estimates and document critical-resource delays. |
| `resource-leveling` | Best Practice 2, pp. 37–38; Best Practice 3, p. 60, note 20 | Logic or constraints used to allocate resources stay in place when more resources are added. Preferential logic added to resolve leveling may need change control. |
| `resource-leveling`, `float` | Best Practice 6, pp. 77, 80–81, 86–87; Best Practice 7, pp. 93, 96 | Resource delays can break the logic-only critical path and mislead float analysis. The driving sequence can include resource dependencies. Using free float avoids moving successors; using total float can move them. |
| `earned-value` | Appendix III, pp. 166–171 | Explains how the schedule underpins earned value management; Table 8 (p. 170) lists ways of measuring progress (0/100, 50/50, percent complete, weighted milestones, units, equivalent units), and the text covers LOE and apportioned effort. |
| `baselines` | Best Practice 10, pp. 135–146 | The baseline is the approved plan that current dates are measured against; it changes only through formal change control, and baseline and trend analysis compare the two. |

<a id="dcma-14pt"></a>
#### DCMA 14-point schedule metrics (DCMA-EA PAM 200.1)

Defense Contract Management Agency. *Earned Value Management System (EVMS) Program Analysis Pamphlet (PAP)*. DCMA-EA PAM 200.1. July 2012. Section 4, "14 Point Schedule Metrics for IMS Analysis", pp. 25–29. Copy at <https://everyspec.com/DoD/DoD-PUBLICATIONS/DCMA-EA_PAM-200-1_10JUL2012_44680/>.

- **Access:** free (a U.S. government work).
- **Resource-leveling access check (2026-11-29):** read the resource-related passages in the public government pamphlet. The full-text review found no leveling procedure.
- **What it is:** fourteen counts over the incomplete activities of a schedule, each with a threshold, meant to start questions rather than to pass or fail a schedule. `totalfloat check` implements them ([CHECKS.md](../CHECKS.md)).

| Capability | Where | Summary |
|---|---|---|
| `relationships` | §4.2 Leads, §4.3 Lags, §4.4 Relationship Types, pp. 25–26 | Leads should not be used; at most 5% of links should carry a lag; at least 90% of links should be FS; SF should be rare and justified. |
| `constraints` | §4.5 Hard Constraints, pp. 26–27 | Counts must start on, must finish on, start no later than and finish no later than as hard; as soon as possible, start no earlier than and finish no earlier than as soft. At most 5% of incomplete activities should carry a hard constraint. |
| `float` | §4.6 High Float, §4.7 Negative Float, p. 27 | Flags total float above 44 working days (more than 5% of activities) and any negative float. |
| `float` | §4.12 Critical Path Test, §4.13 CPLI, p. 29; §3.1.2.3, pp. 16–18 | An intentional slip on the critical path should move the finish (or make its float negative) by the same amount, or logic is broken. CPLI relates the critical path length in work days and its total float, and below 0.95 is a flag; total float is late finish minus early finish. |
| `resource-durations` | §4.10 Resources, p. 28 | Checks that activities with duration carry hours or cost; doesn't address how resources set durations. |
| `resource-leveling` | §4.10 Resources, p. 28 | The metric verifies loading with hours or dollars; it gives no leveling method and does not assess capacity feasibility. |
| `baselines` | §4.8 High Duration, §4.11 Missed Tasks, §4.14 BEI, pp. 27–29; §3.1.2.4, pp. 18–20 | Uses baseline durations and baseline finishes: activities that finished, or will finish, later than their baseline finish, and the ratio of baseline activities finished to those due. |
| `earned-value` | §3.1, pp. 13–21 | SPI, CPI, estimate at completion and their trends. |
| `earned-value` | §2.2 Independent Estimate at Completion, p. 3; §3.1.1.1, p. 14; §3.1.2.1, p. 16 | The cost performance index is earned value over actual cost, and the schedule performance index earned value over planned value. An estimate at completion from the cost index is actual cost plus the budget left divided by that index; a composite estimate divides by the product of the two indices. |

§4.9 (p. 28) also flags forecast dates before the status date and actual dates after it.

<a id="ndia-paseg"></a>
#### NDIA Planning & Scheduling Excellence Guide (PASEG), version 5.0

National Defense Industrial Association, Integrated Program Management Division. *Planning & Scheduling Excellence Guide (PASEG)*. Version 5.0. Arlington, VA: NDIA, September 12, 2022. Linked from <https://www.ndia.org/divisions/ipmd/committees/planning-and-scheduling>; copy at <https://www.humphreys-assoc.com/evms/evms-documents/ndia/PASEG_v5_Sep2022.pdf>.

- **Access:** free.
- **Resource-leveling access check (2026-11-29):** the linked PDF was read; its notice permits redistribution with attribution and the complete notice. NDIA's landing page presented an access challenge.
- **What it is:** an industry guide to building and running an integrated master schedule, including the Generally Accepted Scheduling Principles (chapter 2).

| Capability | Where | Summary |
|---|---|---|
| `relationships` | §5.3 Relationships/Logic, p. 53; §5.4 Lead/Lag Time, p. 56 | Guidance on the link types and on when a lag or lead is justified. |
| `constraints` | §5.5 Task Constraints, p. 59; §5.11, p. 74 | Soft constraints let logic move a task later; hard constraints stop logic moving it at all, or stop it moving later. |
| `calendars` | §5.10 Working Calendars, p. 71; §5.11, p. 74 | Project, task and resource calendars; calendar changes affect both passes; keep the number of calendars within what the team can check. |
| `float` | §5.11 Schedule Calculation Algorithm, p. 74 | Total float is late finish minus early finish, counted in workdays of the task's calendar. Free float is the gap from an activity's early finish to the earliest early start among its successors. |
| `float` | §5.11, pp. 74–76; §10.1 Critical and Driving Path Analysis, p. 138 | The forward pass gives earliest dates and the backward pass latest dates, using calendars, links, lags, durations, constraints and the status date. §10.1 covers critical and driving paths. |
| `float` | §8.1 Horizontal Traceability, p. 101 | An activity with no predecessor or no successor is open-ended ("dangling"): delays on it don't reach other work, so the critical path can't be found reliably. |
| `out-of-sequence` | §9.1.1 Statusing to Time Now, pp. 111–114 | Shows how out-of-sequence status moves forecast dates (Figure 9.1.1-4) and asks for logic to be corrected rather than status entered past it. |
| `loe-summary` | §5.7 Summaries and Hammocks, p. 65; §5.8 Level of Effort, p. 67; §5.9 Apportioned Effort, p. 69 | Summaries roll up dates, hours and cost and should carry no links; hammocks roll up dates and must not drive successors; LOE should be identifiable and never drive discrete work, and links on it may be removed; apportioned effort follows its base task and can't drive a path. |
| `resource-leveling` | §§5.5, 5.10, 6.2, pp. 59–60, 71, 81–84; §13.4, pp. 235–237 | Align requirements with availability and review automated changes. The general guidance warns about undocumented resource logic; the construction section permits documented crew-sequencing links after leveling. Resource calendars can express time-varying quantities. |
| `resource-durations` | §6.2 Resources in the Schedule, pp. 81–85 | Tools compute resource loading from duration, total quantity and time phasing against a task or resource calendar, and their rules differ, so the settings must be understood. |
| `earned-value` | §6.1, p. 80; §10.4 Schedule Execution Metrics, pp. 166–195 | Cost and schedule integration; CPLI, SPI, BEI, current execution index, total float consumption index, earned schedule (SPIt) and an earned-schedule completion date. |
| `baselines` | §4.4 Schedule Baseline vs. Forecast, p. 42; §9.2 Baseline Maintenance, pp. 129–136 | Keeps baseline and forecast dates separate; covers baseline change control and rolling-wave planning. |

### AACE International

<a id="aace-10s-90"></a>
#### AACE 10S-90, Cost Engineering Terminology

AACE International. *Cost Engineering Terminology*. Recommended Practice 10S-90. Online edition, Rev. February 18, 2026. <https://library.aacei.org/terminology/welcome.shtml>

- **Access:** free (<https://web.aacei.org/resources/cost-engineering-terminology>). Each term carries its own revision date.
- **Resource-leveling access check (2026-11-29):** read the free HTML edition named above; no reuse licence stated. The catalogue lists a later PDF revision, June 11, 2026, which was not read.
- **What it is:** AACE's glossary, which its other recommended practices use for their terms.

| Capability | Where (term entries) | Summary |
|---|---|---|
| `relationships` | FINISH-TO-START (FS), START-TO-START (SS), FINISH-TO-FINISH (FF), START-TO-FINISH (SF); LAG and LEAD and their per-type entries | Defines each link type and lag type. SF means the successor can finish only after the predecessor starts. |
| `constraints` | DATE CONSTRAINT | A date imposed on an activity's start or finish, which overrides logic. |
| `calendars` | CALENDAR, PROJECT CALENDAR, RESOURCE CALENDAR | Calendars define working and non-working periods for the project, an activity or a resource. |
| `float` | TOTAL FLOAT (TF), FREE FLOAT, INDEPENDENT FLOAT | Total float: the work periods an activity can slip without delaying project completion or a target milestone. Free float: how far an activity can move past its early dates without pushing any successor past its early dates. Independent float: flexibility that changes no other activity's float. |
| `float`, `out-of-sequence` | LONGEST PATH, LONGEST PATH VALUE, DATA DATE | The longest path is the chain that sets project duration; the data date separates actuals from forecast. |
| `out-of-sequence` | OUT-OF-SEQUENCE PROGRESS, RETAINED LOGIC, PROGRESS OVERRIDE | Out-of-sequence progress is progress recorded while a predecessor is incomplete. Under retained logic the remaining duration waits for predecessors; under progress override it proceeds as if the activity had no predecessor constraints. Software may offer this as a switch. |
| `loe-summary` | HAMMOCK ACTIVITY, LEVEL OF EFFORT (LOE) | A hammock takes its duration from the two points it spans and doesn't change other activities' dates. LOE is support work with no discrete output, and also the earned value technique for it. |
| `resource-leveling` | RESOURCE LEVELING; RESOURCE SMOOTHING; RESOURCE LIMITED SCHEDULING; TIME-LIMITED SCHEDULING | Leveling covers availability and demand variation. Resource smoothing holds completion and stays inside float. Resource-limited scheduling honors capacities; time-limited scheduling can exceed them at late start. |
| `resource-leveling` | RESOURCE LOADING/RESOURCE ALLOCATION; SPLITTING; LEVEL START/SCHEDULE; LEVEL FINISH/SCHEDULE; LEVEL FLOAT; RESOURCE CRITICAL PATH | Allocation assigns resources through calendars; splitting interrupts execution. Leveled dates have distinct names; level float compares leveled finish with late finish. A resource critical path includes resource limits. |
| `baselines` | BASELINE SCHEDULE | The frozen schedule performance is measured against, reset when scope changes significantly. |

<a id="aace-49r-06"></a>
#### AACE 49R-06, Identifying the Critical Path

AACE International. *Identifying the Critical Path*. Recommended Practice 49R-06. Rev. March 5, 2010. <https://web.aacei.org/docs/default-source/toc/toc_49r-06.pdf>

- **Access:** full RP by purchase (free to AACE members). Resource-leveling review on 2026-11-29 read only the public sample's opening text; the full body was not obtained.
- **What it is:** guidance on identifying critical paths.

| Capability | Where | Summary |
|---|---|---|
| `float` | pp. 1–3 | No standard defines how CPM must be calculated, and different tools, or different options in one tool, give different results for the same logic. Gives four common ways to pick the critical path: lowest total float, any negative total float, longest path, and a longest-path value per activity. |
| `float` | p. 3 | Total float is late finish minus early finish, or late start minus early start, and the two can differ. |
| `calendars`, `constraints`, `loe-summary` | p. 3 | Activities on one logical chain can show different float because of date and float constraints, activity calendars, lag calendars, interruptible activities, and hammock, LOE or WBS summary activities. |
| `resource-durations` | p. 2 | Says resource-driven schedules are out of its scope. |
| `resource-leveling` | Public sample, Overview, pp. 1–2 | Defines a resource critical path, then explicitly excludes further treatment of it and of resource-driven schedules. |

<a id="aace-92r-17"></a>
#### AACE 92R-17, Analyzing Near-Critical Paths

AACE International. *Analyzing Near-Critical Paths*. Recommended Practice 92R-17. Rev. October 18, 2017. <https://web.aacei.org/docs/default-source/toc/toc_92r-17.pdf>

- **Access:** purchase (free to AACE members).

| Capability | Where | Summary |
|---|---|---|
| `float` | Purpose and introduction, pp. 1–2 | Near-critical activities are at risk of becoming critical if delayed; the RP sets out how to identify them and track and trend them across updates. |

### Earned value

<a id="dod-evmsig"></a>
#### DoD Earned Value Management System Interpretation Guide (EVMSIG)

U.S. Department of Defense. *Earned Value Management System Interpretation Guide (EVMSIG)*. March 14, 2019. Listed at <https://www.acq.osd.mil/asda/dpc/api/ipm/policy-guidance.html>; copy at <https://www.humphreys-assoc.com/evms/evms-documents/dod/DoD_EVMSIG_14MAR2019.pdf>.

- **Access:** free (a U.S. government work).

| Capability | Where | Summary |
|---|---|---|
| `earned-value` | §3.5 Guideline 10, pp. 28–30; §3.7 Guideline 12, p. 32; §5.1 Guideline 22, p. 53; §7.2 Definitions, pp. 78–89 | Work is planned as discrete, LOE or apportioned effort. Discrete work earns value by an objective measure of progress; LOE earns it with the passage of time, so its earned value always equals its planned value. The glossary names the techniques (milestone, percent complete, 50/50, 0/100 and others). Schedule and cost variance are calculated at least monthly; schedule variance is expressed in money, not time. |
| `earned-value` | §7.2 Definitions: ACWP, p. 78; BAC, BCWP and BCWS, p. 79; cost variance, p. 80; EAC and ETC, p. 82; schedule variance, p. 87 | Actual cost, earned value (BCWP) and planned value (BCWS) may each be given for one period or cumulative to date. The estimate at completion is actual cost plus the estimate to complete. Cost variance is earned value less actual cost, and schedule variance earned value less planned value. The glossary also defines a milestone as a zero-duration event (p. 84). |
| `loe-summary` | §3.7 Guideline 12, pp. 32–33; §3.5, p. 29 | LOE is limited to work that has no measurable output or can't practicably be measured; apportioned effort earns value in proportion to its base work. |
| `baselines` | §3.3 Guideline 8, pp. 23–25; §6.2 Guideline 29, pp. 67–69 | Sets up the time-phased performance measurement baseline and keeps it reconciled under change control. |
| `relationships`, `float` | §3.1 Guideline 6, pp. 18–21 | The schedule should be a networked integrated master schedule that shows the sequence and interdependencies of the work and yields critical and driving paths. |

### Reference works

<a id="wikipedia-drag"></a>
#### Wikipedia, Critical path drag

Wikipedia contributors. "Critical path drag." *Wikipedia, The Free Encyclopedia*. Revision 1383496446, last edited 3 November 2026. <https://en.wikipedia.org/wiki/Critical_path_drag>

- **Access:** free. The text is licensed under CC BY-SA 4.0; we cite it and write our rule in our own words. Checked 2026-12-25.
- **What it is:** an encyclopedia article on the drag metric that Stephen Devaux introduced in *Total Project Control* (Wiley, 1999), which it cites. We haven't read the book; the article is the source we read. Devaux's article "The Drag Efficient" (*Defense AT&L*, January–February 2012), also cited there, couldn't be fetched when this entry was written.

| Capability | Where | Summary |
|---|---|---|
| `float` | Definition; Computing drag | Drag is how much time an activity on the critical path adds to the project's duration: the most it could be shortened before another path sets the finish or its duration reaches zero. With finish-to-start links alone, it is the activity's remaining duration when nothing runs beside it, and otherwise the lesser of that and the least total float of the work running beside it. Activities off the critical path have float, so they add nothing to the duration. |
| `relationships`, `float` | Computing drag | With start-to-start, finish-to-finish and start-to-finish links and lags, the article says working drag out gets complicated, and gives a quick rule for an activity with start-to-start successors. |
| `float` | Drag cost | Drag cost is drag times the cost of each unit of project time. |

### Papers

<a id="lyaschenko-2024"></a>
#### Lyaschenko (2024), Critical Path Drag and Activity Spread

Lyaschenko, Alex. "Project Delivery Plan Optimisation Metrics: Critical Path Drag and Activity Spread." *PM World Journal* 13, no. 10 (October/November 2024). <https://pmworldlibrary.net/wp-content/uploads/2024/11/pmwj146-OctNov2024-Lyaschenko-Project-Delivery-Plan-Optimisation-Metrics.pdf>

- **Access:** free to read online; © 2024 Alex Lyaschenko. Read 2026-12-26. Pages below are the paper's own (of 24).
- **What it is:** a paper on Devaux's drag metric that restates its definitions from *Total Project Control* and works through cases the textbook formula doesn't cover: several calendars, start-to-start and finish-to-finish logic, lags and resource limits.

| Capability | Where | Summary |
|---|---|---|
| `float` | pp. 3–5 | Devaux's two definitions: the time an activity adds to the project, and the time saved by shortening or removing it. Drag is zero off the critical path, the duration with nothing in parallel, and otherwise the lesser of the duration and the least float of parallel work. Drags don't add up across activities. |
| `float`, `calendars` | pp. 5–9 | With several calendars, work off the critical path can still shorten the project, and a drag measured in working days differs from one measured in elapsed time. Drag is worked out by setting the activity's duration to zero and comparing, and is best given in the unit of the activity's duration and float; a separate elapsed drag gives the change in calendar time. Whether the project's start or finish date is compared matters for work not yet started. |
| `relationships`, `float` | pp. 10–12 | Through finish-to-finish and start-to-start logic, removing an activity can lengthen the project. Under the first definition its drag is zero; under the second it is negative. |
| `relationships`, `float` | pp. 15–16 | Drag on a lag is a property of the link and is measured separately, by setting the lag to zero. |
| `resource-leveling`, `float` | pp. 16–18 | Drag worked out without resource limits can mislead on a schedule that has them. |

<a id="kelley-walker-1959"></a>
#### Kelley and Walker (1959), Critical-Path Planning and Scheduling

Kelley, James E., Jr., and Morgan R. Walker. "Critical-Path Planning and Scheduling." In *Papers Presented at the December 1–3, 1959, Eastern Joint IRE-AIEE-ACM Computer Conference*, 160–173. New York: ACM, 1959. <https://doi.org/10.1145/1460299.1460318>

- **Access:** purchase from the ACM Digital Library; a free scan is hosted by Mosaic Projects (<https://mosaicprojects.com.au/PDF/PM-History_Critical_Path_Planning_&_Scheduling_Kelley_and_Walker_1959.pdf>). Pages below are the proceedings' page numbers.
- **What it is:** the founding paper of CPM, by Kelley (Remington Rand) and Walker (DuPont). It uses activity-on-arrow diagrams: jobs are arrows and events are nodes.

| Capability | Where | Summary |
|---|---|---|
| `relationships` | pp. 161–162 | One kind of dependency: arrows meet at events, and a job can start only when the event at its tail has occurred, that is, when every job ending there is done. |
| `float` | pp. 162–163 | Earliest event times from a forward pass, latest from a backward pass against a fixed completion time; the earliest and latest start and finish of each job follow from them. A job whose available time equals its duration is critical, and critical jobs form at least one continuous path from start to end; other jobs are "floaters" (p. 163). |
| `float` | p. 163 | Defines four floats from event times: total float, free float, independent float (never below zero), and interfering float (an event's latest minus earliest time). |
| `resource-durations` | pp. 164ff. | Each job has a direct-cost curve between a normal and a crash duration; the paper finds the cheapest set of durations for each project length. This is time–cost trade-off, not durations computed from resource units. |

<a id="fondahl-1961"></a>
#### Fondahl (1961), A Non-Computer Approach to the Critical Path Method

Fondahl, John W. *A Non-Computer Approach to the Critical Path Method for the Construction Industry*. Technical Report No. 9. Stanford, CA: Department of Civil Engineering, Stanford University, 1961; 2nd ed., 1962.

- **Access:** free. The 1962 second edition is a public-domain scan on HathiTrust (<http://hdl.handle.net/2027/mdp.39015000453970>). Pages below are the report's printed page numbers in that edition.
- **What it is:** the first description of activity-on-node ("circle and connecting line") networks, worked by hand. Later precedence diagramming builds on it.

| Capability | Where | Summary |
|---|---|---|
| `relationships` | pp. 19–20 | Every link is finish-to-start: an operation starts when its predecessors finish. Where a bar chart would show overlap, the operations are split so that only the dependent parts are linked. SS, FF and SF links with lags came later. |
| `calendars` | p. 26 | Times may be in working or calendar days; deliveries quoted in calendar days have to be converted to working days so the network stays in one unit. |
| `float` | pp. 26–28 | Forward pass in operation-number order; backward pass from the earliest project finish; operations with zero total float are critical, and at least one chain of them runs from start to finish. |
| `float` | pp. 27–29 | Total float is latest finish minus earliest finish (the same as latest start minus earliest start). Free float is the gap from an operation's earliest finish to the earliest early start of the operations that follow it. Interfering float is total float minus free float. |
| `relationships`, `float` | pp. 41–42 | Uses "lag" for the computed gap between an operation's earliest finish and a follower's earliest start, not an input delay: a zero-gap link is drawn doubled, and a chain of them marks the critical path. |
| `resource-durations` | pp. 41ff. | Shortens a project by crashing critical operations in order of cost slope (time–cost trade-off). |

### Textbooks

<a id="hendrickson-pmc"></a>
#### Hendrickson, Project Management for Construction

Hendrickson, Chris. *Project Management for Construction: Fundamental Concepts for Owners, Engineers, Architects and Builders*. Version 2.2. Pittsburgh: Carnegie Mellon University, 2008. First edition with Tung Au, Prentice Hall, 1989. <https://www.cmu.edu/cee/projects/PMbook/index.html>

- **Access:** free online. The address now redirects to an updated adaptation, *Project Management for Construction (and Deconstruction)* (Hendrickson, Haas and Au, eCampusOntario). Chapter pages under the old address still served version 2.2 when this entry was written; section numbers below are from version 2.2.
- **Resource-leveling access check (2026-11-29):** read [chapter 10](https://www.cmu.edu/cee/projects/PMbook/10_Fundamental_Scheduling_Procedures.html) and [chapter 11](https://www.cmu.edu/cee/projects/PMbook/11_Advanced_Scheduling_Techniques.html), version 2.2. The preface permits educational reproduction with citation.
- **What it is:** a standard construction management textbook. Chapters 10 to 12 cover CPM scheduling and control.

| Capability | Where | Summary |
|---|---|---|
| `relationships` | §10.6, §10.7 | Activity-on-node networks with SS, FF, SF and FS links, each with a lead or lag, and the calculations for them. |
| `constraints` | §10.6, §10.7 | Activity "windows" (an earliest start or latest finish) limit when an activity may be scheduled; they are treated as a special case of precedence constraints. |
| `calendars` | §10.5 | Converting project day numbers to calendar dates skips weekends and holidays unless the planner overrides it; shifts and hours per day can be set to match estimating units. |
| `float` | §10.2, §10.3 | The critical path and the forward and backward passes. |
| `float` | §10.4 | Free float, independent float and total float. Independent float is never more than free float, which is never more than total float; all three are zero on the critical path. |
| `resource-leveling` | §§10.5, 10.8–10.9, Table 10-14; §11.5 | Describes smoothing within float and a late-start-priority heuristic that resolves conflicts one resource at a time. The text warns that this heuristic ignores resource trade-offs and changing late starts; ties are unspecified. Experienced review is required. |
| `resource-durations` | §10.8, §10.9; §11.4 | Resource-constrained scheduling by heuristics, for example delaying the competing activity with the later late start; durations change with the type and amount of resources applied (crashing). |

Sections 12.6 and 12.7 cover updating the schedule with actual progress; we found no treatment of out-of-sequence progress there. The book doesn't cover earned value by name (chapter 12 compares budgeted and actual cost).

### Resource leveling literature and further guidance

<a id="nasa-smh"></a>
#### NASA Schedule Management Handbook, 2010 and Revision 2

National Aeronautics and Space Administration. *NASA Schedule Management Handbook*. NASA/SP-2010-3403, January 2010; and Revision 2, effective March 15, 2024, Office of the Chief Financial Officer. [NASA guidance index](https://www.nasa.gov/ocfo/ppc-corner/ppc-guidance-documents/).

- **Access (checked 2026-11-29):** free government publications. Read the [2010 edition](https://www.nasa.gov/wp-content/uploads/2020/07/420297main_nasa-sp-2010-3403.pdf) and [Revision 2](https://www.nasa.gov/wp-content/uploads/2024/09/schedule-management-handbook-20240315-update.pdf). Printed page numbers below; Revision 2 has no SP number on its cover.
- **What it is:** agency guidance for schedule development and control.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | 2010, §5.6.2, p. 44; glossary, p. 94 | Leveling moves tasks within logic and constraints to even demand. Recommends loading and leveling analysis before baseline approval. |
| `resource-leveling` | Rev. 2, §5.5.12.1.2, pp. 131–134 (TOC numbers it .1.3) | Discusses manual and automated leveling; warns about hidden delays, skill differences and unchecked results. Review small portions and validate with management. |
| `resource-leveling` | Rev. 2, §§5.5.8.3, 5.5.9.2, 5.5.12.1, pp. 105, 107, 126–130 | Record resource quantities and calendars; use calendars for equipment downtime and understand their interaction with task calendars. |

<a id="pmi-scheduling-2011"></a>
#### PMI Practice Standard for Scheduling, second edition

Project Management Institute. *Practice Standard for Scheduling*. 2nd ed., 2011. ISBN 978-1-935589-24-2. [Full publisher PDF](https://www.pmi.org/-/media/pmi/documents/public/pdf/certifications/practice-standard-scheduling.pdf).

- **Access (checked 2026-11-29):** free to read at the publisher URL; copyright PMI, all rights reserved. Read relevant passages through the web PDF reader; direct download returned HTTP 403. The third edition (2019) body was not read.
- **What it is:** good practices and a catalogue of schedule model components.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | §3.2.6, pp. 31–32 | Choose algorithms and settings; consider duration/capacity trade-offs and review allocations across all work. Discourages adjusting logic or constraints merely to force leveling. |
| `resource-leveling` | §3.4.3, p. 36; chapter 4, p. 51; glossary, pp. 129–130 | Excludes LOE from leveling. Identifies distinct resource-leveled dates; defines resource-limited float against CPM late finish. Resource calendars express availability. |

<a id="aace-rp-catalogue"></a>
#### AACE recommended-practice catalogue and public samples

AACE International. [Recommended Practices](https://web.aacei.org/resources/recommended-practices), and the linked [Current RPs catalogue](https://www.pathlms.com/aace/courses/2928).

- **Access (checked 2026-11-29):** public catalogue and samples; full RPs are member access or purchase under a single-user licence. Full bodies listed here were not read.
- **What it is:** a discovery index for relevant standards; headings establish coverage only.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | Current RPs list; 29R-03, 53R-06, 78R-13 sample tables of contents | Identifies resource leveling/smoothing in forensic analysis and leveled schedules in update and baseline review. No title in the catalogue specifically names a standalone resource-leveling practice. |

<a id="aace-29r-03"></a>
#### AACE 29R-03, Forensic Schedule Analysis

AACE International. *Forensic Schedule Analysis*. RP 29R-03, Rev. April 25, 2011. [Public sample](https://web.aacei.org/docs/default-source/toc/toc_29r-03.pdf).

- **Access (checked 2026-11-29):** free sample only; full RP is member access or purchase. Copyright AACE.
- **What it is:** a public contents preview of the named RP.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | TOC, §4.3.D.1, p. 120 | The public contents list a resource-leveling and smoothing subsection under critical-path alteration techniques; that subsection was not read. |
| `finish-attribution` | [AACE public course abstract, CDR-4463](https://www.pathlms.com/aace/courses/2926/video_presentations/357181) | The AACE conference abstract describes using a progress-only intermediate update to isolate progress-related changes. |

<a id="aace-53r-06"></a>
#### AACE 53R-06, Schedule Update Review – As Applied in Engineering, Procurement and Construction

AACE International. *Schedule Update Review – As Applied in Engineering, Procurement and Construction*. RP 53R-06, Rev. August 14, 2008. [Public sample](https://web.aacei.org/docs/default-source/toc/toc_53r-06.pdf).

- **Access (checked 2026-11-29):** free sample only; full RP is member access or purchase. Copyright AACE.
- **What it is:** a public contents preview of the named RP.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | TOC, Additional Topics | Lists resource-leveled schedules as a submittal; the body was not read. |

<a id="aace-78r-13"></a>
#### AACE 78R-13, Original Baseline Schedule Review – As Applied in Engineering, Procurement, and Construction

AACE International. *Original Baseline Schedule Review – As Applied in Engineering, Procurement, and Construction*. RP 78R-13, Rev. October 23, 2014. [Public sample](https://web.aacei.org/docs/default-source/toc/toc_78r-13.pdf).

- **Access (checked 2026-11-29):** free sample only; full RP is member access or purchase. Copyright AACE.
- **What it is:** a public contents preview of the named RP.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | TOC, Additional Topics | Lists resource-leveled schedules; the body was not read. |

<a id="sprecher-kolisch-drexl-1995"></a>
#### Sprecher, Kolisch and Drexl: schedule classes

Sprecher, Arno; Kolisch, Rainer; Drexl, Andreas. “Semi-Active, Active, and Non-Delay Schedules for the Resource-Constrained Project Scheduling Problem.” *European Journal of Operational Research* 80(1) (1995), 94–102. DOI 10.1016/0377-2217(93)E0294-8.

- **Access (checked 2026-11-29):** read [Kiel working paper 307 (1993)](https://www.econstor.eu/handle/10419/155398), pp. 3–12, from the PDF downloaded earlier in this review. EconStor subsequently presented an access challenge. Its cover allows personal/scholarly copying and prohibits public redistribution; no open licence.
- **What it is:** formal definitions and counterexamples for the basic RCPSP.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | Working paper §§2–4, pp. 3–12 | Defines local/global shifts, semi-active, active and non-delay schedules. Non-delay is a subset of active; an optimum for a regular objective can lie outside the non-delay set. The unit-time construction defines a schedule class. Implementing splitting is outside its scope. |

<a id="kolisch-1996"></a>
#### Kolisch: serial and parallel schedule generation

Kolisch, Rainer. “Serial and Parallel Resource-Constrained Project Scheduling Methods Revisited: Theory and Computation.” *European Journal of Operational Research* 90(2) (1996), 320–333. DOI 10.1016/0377-2217(95)00357-6.

- **Access (checked 2026-11-29):** read [Kiel working paper 344 (1994)](https://www.econstor.eu/handle/10419/155418), printed pages below, from the earlier download. Reopening met an access challenge. EconStor permits personal/scholarly use and restricts redistribution.
- **What it is:** schemes, priority rules and a comparison on 308 solved 30-activity instances.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | Working paper §§2–4, pp. 2–9 | The serial scheme places activities at earliest feasible positions; parallel advances time and dispatches eligible work. Ties use smallest labels. Assumes fixed durations, zero-lag FS logic and constant renewable capacity. |
| `resource-leveling` | §5.1, Table 1, p. 10; §5.2, Tables 3–4, pp. 11–12; §6, pp. 16–17 | Compares LST, LFT, MTS, dynamic slack and resource-based priorities. LST/LFT lead this experiment; parallel leads single-pass runs, while serial benefits from larger samples. Neither universally dominates. |

<a id="kolisch-hartmann-1999"></a>
#### Kolisch and Hartmann: classification of heuristics

Kolisch, Rainer; Hartmann, Sönke. “Heuristic Algorithms for the Resource-Constrained Project Scheduling Problem: Classification and Computational Analysis.” In J. Węglarz (ed.), *Project Scheduling: Recent Models, Algorithms and Applications*, 1999, pp. 147–178. DOI 10.1007/978-1-4615-5533-9_7.

- **Access (checked 2026-11-29):** free [author chapter](https://www.om-db.wi.tum.de/psplib/files/unsorted%20files/handbook1.pdf), titled “Heuristic Algorithms for Solving…”; no reuse licence stated. Also read [Kiel working paper 469 (1998)](https://www.econstor.eu/handle/10419/147576), with EconStor personal/scholarly-use terms; reopening met a challenge. Locations below use the author chapter section numbering.
- **What it is:** a classification and computational comparison of heuristic approaches.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | §§7.1–7.2 | Basic RCPSP is NP-hard. Both SGS implementations described have O(n²K) complexity for n activities and K resources, using event-based feasibility search under the stated model. |
| `resource-leveling` | §§7.3.1–7.3.2 | Describes deterministic multiple-priority runs, random sampling and alternating forward/backward scheduling. Priority values can be static or recomputed; complete tie rules are required. |

<a id="hartmann-kolisch-2000"></a>
#### Hartmann and Kolisch: experimental evaluation

Hartmann, Sönke; Kolisch, Rainer. “Experimental Evaluation of State-of-the-Art Heuristics for the Resource-Constrained Project Scheduling Problem.” *European Journal of Operational Research* 127(2) (2000), 394–407. DOI 10.1016/S0377-2217(99)00485-3. [Article](https://www.om-db.wi.tum.de/psplib/files/unsorted%20files/Hartmann-Kolisch-00.pdf).

- **Access (checked 2026-11-29):** free author-hosted copy on PSPLIB; copyright Elsevier, all rights reserved. Also read Kiel working paper 476 (1998), under EconStor personal/scholarly-use terms. References here use journal pages.
- **What it is:** a controlled comparison of 16 heuristics on PSPLIB.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | §§2–3, pp. 395–405, especially §3.2 | Compares priority-rule sampling and metaheuristics with fixed schedule-count budgets. Activity-list representations perform well. Serial sampling leads on J30; parallel sampling can lead on J120. Results depend on instance and budget. |

<a id="kolisch-hartmann-2006"></a>
#### Kolisch and Hartmann: updated comparison

Kolisch, Rainer; Hartmann, Sönke. “Experimental Investigation of Heuristics for Resource-Constrained Project Scheduling: An Update.” *European Journal of Operational Research* 174(1) (2006), 23–37. DOI 10.1016/j.ejor.2005.01.065.

- **Access (checked 2026-11-29):** read [accepted manuscript, February 18, 2005](https://www.om-db.wi.tum.de/psplib/files/unsorted%20files/KH-18-2-05.pdf), linked by PSPLIB. Its cover requests permission to copy, cite or distribute. The bibliographic citation above is to the published article; no manuscript text or file is reproduced. Page references below identify the copy read.
- **What it is:** an updated heuristic comparison and analysis of improvement passes.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | Manuscript §2.4, pp. 6–7 | Forward-backward improvement shifts work right to latest feasible positions then left to earliest feasible positions; discusses double justification and related approaches. |
| `resource-leveling` | §3, pp. 7–14, Tables 1–3 | Tests J30/J60/J120 at 1,000, 5,000 and 50,000 schedules. J30 uses known optima; larger sets use critical-path lower bounds. Improvement helps; neither SGS consistently leads. Every improvement pass counts toward the budget. |

<a id="hartmann-briskorn-2010"></a>
#### Hartmann and Briskorn: RCPSP extensions

Hartmann, Sönke; Briskorn, Dirk. “A Survey of Variants and Extensions of the Resource-Constrained Project Scheduling Problem.” *European Journal of Operational Research* 207(1) (2010), 1–14. DOI 10.1016/j.ejor.2009.11.005. [Institutional record](https://www.econstor.eu/handle/10419/45542).

- **Access (checked 2026-11-29):** free author manuscript downloaded during this review (26 pages, first page identifies the published article). The institutional record now presents an access challenge. Copyright Elsevier is stated on the manuscript; no open reuse licence stated. Locations below are manuscript sections and printed pages.
- **What it is:** a survey that points to primary studies of extended scheduling models; those cited studies have not all been read.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | §2.1, p. 3; §§3.1–3.3, pp. 6–7 | Surveys arbitrary preemption, limited interruptions and calendar-only breaks; generalized minimum/maximum lags and release/deadline bounds. Maximum lags can make feasibility NP-complete. |
| `resource-leveling` | §4.6, p. 11; §5.4, pp. 13–14; §§6.1–6.2, pp. 16–17 | Covers time-varying capacity, demand-smoothing objectives and multi-project networks with shared pools, weighted tardiness and other objectives. |

<a id="harris-pack-1989"></a>
#### Harris: PACK, 1989 text

Harris, Robert B. *Packing Method for Resource Leveling (PACK)*. 1989. `150-PACK.pdf` in Photios Ioannou's *CEE536—Planning Scheduling and Control: Class Notes—Fall 2025*. University of Michigan Deep Blue, [collection record](https://hdl.handle.net/2027.42/201907), [PDF](https://backend.production.deepblue-documents.lib.umich.edu/server/api/core/bitstreams/1b8c5698-1cd9-4901-a95b-84c87f529f8d/content).

- **Access (checked 2026-11-29):** free university download; no open reuse licence found. Read Harris's printed pp. 1–20; appended teaching commentary was excluded. The 1990 journal version remains unread.
- **What it is:** a fixed-finish smoothing heuristic.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | Assumptions and priorities, pp. 2, 5–7; outline, pp. 12–14 | Fixed durations/demands, no interruption; largest rate, least float, largest sequence step; remaining activity ties arbitrary. Earliest position wins score ties. |
| `resource-leveling` | Assignment penalties, pp. 6–8; example, pp. 15–20 | Neighbor penalties account for logic. The example illustrates smoothing; no comparative benchmark or capacity-feasibility guarantee is given. |

<a id="neumann-schwindt-zimmermann-2003-preview"></a>
#### Neumann, Schwindt and Zimmermann: front matter only

Neumann, Klaus; Schwindt, Christoph; Zimmermann, Jürgen. *Project Scheduling with Time Windows and Scarce Resources*. 2nd ed., Springer, 2003. DOI 10.1007/978-3-540-24800-2. [Publisher](https://link.springer.com/book/10.1007/978-3-540-24800-2), [free front matter](https://link.springer.com/content/pdf/bfm:978-3-540-24800-2/1).

- **Access (checked 2026-11-29):** free prefaces and contents; copyright Springer, all rights reserved. Technical chapters require institutional access or purchase and remain unread.
- **What it is:** a coverage preview; it supplies no algorithmic evidence here.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | Prefaces, pp. v–ix; contents, pp. xi–xiii | Identifies minimum/maximum lags (§1.1), serial/parallel generation (§§2.6.4–2.6.5), calendarization (§2.11) and resource-leveling methods (§3.6.2). Only the headings and prefaces were read. |

<a id="lee-1975"></a>
#### Lee: multi-resource leveling inside float

Lee, ChungUng. *A Multi-Resource Leveling Algorithm for Project Networks*. M.S. thesis, Naval Postgraduate School, September 1975. [Institutional record](https://hdl.handle.net/10945/20958). [PDF](https://calhoun.nps.edu/server/api/core/bitstreams/3f0d483c-bc25-4d4c-8f84-2180720cac86/content).

- **Access (checked 2026-11-29):** free from Calhoun, NPS. Approved for public release and unlimited distribution; repository also reserves the owner's copyright.
- **What it is:** a heuristic extension and a secondary account of Burgess–Killebrew through Moder and Phillips (1970); neither original was read.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | §I.B, pp. 7–8; Appendix, pp. 28–29 | Restates the sum-of-squared-demand method: visit slack activities in reverse precedence order, search later positions, prefer latest on equal scores, repeat to no improvement, then try other precedence-feasible lists. |
| `resource-leveling` | §§I.C–II, pp. 8–15; §IV, pp. 25–27 | Uses multi-resource squared deviations over each resource's span, adds leftward shifts, and discusses trade-offs. Fixed finish, fixed demands and non-interruption are assumptions; individual moves can miss joint improvements. |

<a id="kim-2003"></a>
#### Kim: resource-constrained CPM and multiple calendars

Kim, Kyunghwan. *A Resource-constrained CPM (RCPM) Scheduling and Control Technique with Multiple Calendars*. Ph.D. dissertation, Virginia Tech, June 12, 2003. [Institutional record](https://vtechworks.lib.vt.edu/handle/10919/28139). [PDF](https://vtechworks.lib.vt.edu/bitstreams/5db966da-c281-4676-93d4-6345acb83d1f/download).

- **Access (checked 2026-11-29):** free university repository download; In Copyright, ©2003 Kyunghwan Kim. Read conceptual/model passages only; excluded commercial-tool output and implementation chapters.
- **What it is:** a resource-link approach to float, with its own limitations and multiple-calendar extension. This is a separate source from the unread “Phantom Float” journal article.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | §§1.2, 2.1–2.3, pp. 4–20; §§3.1–3.2, pp. 29–37 | A logic-only backward pass after resource scheduling can create phantom float. RCPM records resource links, runs a backward pass, and searches for further dependencies. Serial priorities end with smallest ID. |
| `resource-leveling`, `float` | §3.2.2, pp. 31–33; §§3.2.3–3.2.4, pp. 34–36; §8.3.2, pp. 146–147 | Links go from the just-finished activities whose extension delays a placed activity, or from one chosen by the most resources when none does alone. A backward pass over logic and links gives float; each activity is then delayed through its float, and a link is added where a resource cuts it short. |
| `resource-leveling` | Chapter 4, §§4.2, 4.4–4.5, 4.7, pp. 40–68, 81–90; §8.3.1–8.3.3, pp. 144–148 | Extends to multiple activity calendars; explains shared float, imperfect resource-link selection and the stability/flexibility trade-off when links are retained at updates. Basic RCPM assumes constant limits and excludes splitting. |

<a id="wiest-1963"></a>
#### Wiest: limited-resource slack and critical sequences

Wiest, Jerome D. *The Scheduling of Large Projects with Limited Resources*. Ph.D. thesis, Carnegie Institute of Technology, May 1963; ONR Research Memorandum 113, DTIC AD0469503. [DTIC address](https://apps.dtic.mil/sti/pdfs/AD0469503.pdf); [government-document mirror](https://archive.org/details/DTIC_AD0469503).

- **Access (checked 2026-11-29):** free, approved for public release and unlimited distribution. Read chapter 3 of the public DTIC scan via its archive mirror; DTIC displayed a maintenance page earlier and returned HTTP 403 on the final URL check. The thesis title page says 1963; an earlier memorandum cover has an ambiguous year. This is a separate source from the unread 1964/1967 journal papers.
- **What it is:** early definitions of slack and critical sequences under resource limits. Commercial-program comparisons were excluded from the reading.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | Chapter 3, pp. 37–50 | Resource-feasible early/late schedules can be nonunique. Slack is conditional on a chosen pair of schedules and shifting rules; critical sequences can include technological and resource hand-offs. |
| `resource-leveling`, `float` | Chapter 3, pp. 41–42, 48–50 | Slack measured up to the first delay that doesn't fit is convex. A critical sequence joins technological and resource sequences. |
| `resource-leveling` | Chapter 3, pp. 57–59 | Time-varying limits can leave a schedule with no continuous activity critical sequence, even when it cannot be shortened. |

<a id="nisar-yamamoto-suzuki-2013"></a>
#### Nisar, Yamamoto and Suzuki: resource-dependent CPM

Nisar, Salman Ali; Yamamoto, Koshi; Suzuki, Koji. “Resource-Dependent Critical Path Method for Identifying the Critical Path and the ‘Real Floats’ in Resource-Constrained Project Scheduling.” *Journal of JSCE, Ser. F4* 69(4) (2013), I_97–I_107. DOI 10.2208/jscejcm.69.I_97. [Article and PDF](https://www.jstage.jst.go.jp/article/jscejcm/69/4/69_I_97/_article).

- **Access (checked 2026-11-29):** free access at J-STAGE; copyright Japan Society of Civil Engineers, no CC licence stated. Read §§1–4; excluded §5 commercial-tool example.
- **What it is:** an alternative resource-link and reverse-scheduling method.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling`, `float` | §4, p. I_101 | A strict resource precedence relation: a predecessor's delay moves its successor's start by the same amount. |
| `resource-leveling` | §§2–3, pp. I_98–I_103 | Derives late dates from reversed resource scheduling, then creates resource links. Stated scope is a single resource and FS relationships; the resource sequence affects resulting float and links. |

<a id="kolisch-sprecher-1997"></a>
#### Kolisch and Sprecher: PSPLIB

Kolisch, Rainer; Sprecher, Arno. “PSPLIB – A Project Scheduling Problem Library.” *European Journal of Operational Research* 96(1) (1997), 205–216. DOI 10.1016/S0377-2217(96)00170-1. [Published scan](https://www.om-db.wi.tum.de/psplib/files/unsorted%20files/Kolisch-Sprecher-96.pdf).

- **Access (checked 2026-11-29):** free author-hosted scan, copyright Elsevier, all rights reserved. The scan prints 1996; issue metadata gives 1997.
- **What it is:** the model, generator and original benchmark design.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | §§2–4, pp. 206–211 | Integer durations, FS precedence, constant renewable limits, no preemption; describes single- and multi-mode sets and generator parameters. Standard J30/J60 sets contain 480 instances each. |
| `resource-leveling` | §§5–6, pp. 212–214 | Distinguishes optimal results from best-known heuristic values and describes result submission and extensions with minimum/maximum lags. |

<a id="psplib"></a>
#### PSPLIB benchmark site

Technical University of Munich. *PSPLIB: Project Scheduling Problem Library*. [Library](https://www.om-db.wi.tum.de/psplib/library.php), [data families](https://www.om-db.wi.tum.de/psplib/data.php), [single-mode downloads](https://www.om-db.wi.tum.de/psplib/getdata.php?mode=sm), [time-varying instances](https://www.om-db.wi.tum.de/psplib/newinstances.php).

- **Access (checked 2026-11-29):** free downloads, no login. Library page invites researchers to download sets for algorithm evaluation and contribute results. No general redistribution licence found on the reviewed pages; this is not a software-style open licence.
- **What it is:** instances, best-known solutions, proven bounds and papers. No instance files are added to this repository.

| Capability | Where | Summary |
|---|---|---|
| `resource-leveling` | Library; single-mode download explanations; j301_1.sm format | Standard sets distinguish heuristic values, lower bounds and proven optima. A basic .sm file has successor lists, durations/demands and fixed availability; no calendars, typed lags or splitting fields. |
| `resource-leveling` | Data families; New instances | Separately offers time-varying capacity/request families and links to RCPSP/max collections. Their coverage and terms must be checked separately from the base sets. |

## Vendor documentation and published schemas

The second source class in [ARCHITECTURE.md, Scheduling rules](../ARCHITECTURE.md#scheduling-rules): what a vendor publishes openly about what a setting means and which file field holds it, cited and never copied.

Only openly licensed vendor material is cited. For Microsoft Project, that's the two documentation sets below, published in GitHub repositories under CC BY 4.0 and MIT. Primavera P6 has no openly licensed documentation, so P6 facts come from the other source classes: the standards and literature above, the files themselves (`docs/xer-format.md`), MPXJ's code lists (`format-fact`, below) and our own choices.

URLs were checked on 2026-11-17.

### Microsoft Project

<a id="msp-xml-schema"></a>
#### Project XML Data Interchange Schema Reference (MSPDI)

Microsoft, *Project XML Data Interchange Schema Reference*, written for the Project 2007 schema `mspdi_pj12.xsd` and since extended with later elements (`AgileMode`, for example). Repository: <https://github.com/MicrosoftDocs/office-developer-msproject-xml-docs>, folder `project-xml-data-interchange/`. Terms: CC BY 4.0 for documentation (`LICENSE`) and MIT for code (`LICENSE-CODE`); the repository doesn't say which covers the schema fragments. Tags: `file-format`, and through its elements all capabilities.

The schema itself is published in sections, one page per top-level element (for example [XML Schema for the Project Element](https://github.com/MicrosoftDocs/office-developer-msproject-xml-docs/blob/main/project-xml-data-interchange/xml-schema-for-the-project-element.md)); no single public `.xsd` download was found. The structure pages:

| Page | Tags |
|---|---|
| [Project XML Data Interchange Schema Reference](https://github.com/MicrosoftDocs/office-developer-msproject-xml-docs/blob/main/project-xml-data-interchange/project-xml-data-interchange-schema-reference.md) | `file-format` |
| [Project Elements and XML Structure](https://github.com/MicrosoftDocs/office-developer-msproject-xml-docs/blob/main/project-xml-data-interchange/project-elements-and-xml-structure.md): project-level settings such as `StatusDate`, `CriticalSlackLimit`, `MultipleCriticalPaths`, `HonorConstraints`, `SplitsInProgressTasks`, the `MoveCompleted…`/`MoveRemaining…` options, `DefaultTaskType`, `NewTasksEffortDriven`, `EarnedValueMethod` (percent complete or physical percent complete), and the default `MinutesPerDay`, `MinutesPerWeek` and `DaysPerMonth` | `file-format`, `out-of-sequence`, `float`, `constraints`, `resource-durations`, `earned-value`, `calendars` |
| [Task Elements and XML Structure](https://github.com/MicrosoftDocs/office-developer-msproject-xml-docs/blob/main/project-xml-data-interchange/task-elements-and-xml-structure.md): task fields such as `TotalSlack`, `FreeSlack`, `Critical`, `Summary`, `ConstraintType`, `Type`, `EffortDriven`, `PredecessorLink` with `LinkLag` and `LagFormat`, `Baseline`, `BCWS`, `BCWP`, `ACWP`, and `PhysicalPercentComplete` (the share of work done, usable for earned value) | `file-format`, `float`, `relationships`, `constraints`, `loe-summary`, `resource-durations`, `baselines`, `earned-value` |
| [Calendar Elements and XML Structure](https://github.com/MicrosoftDocs/office-developer-msproject-xml-docs/blob/main/project-xml-data-interchange/calendar-elements-and-xml-structure.md) | `file-format`, `calendars` |
| [Assignment Elements and XML Structure](https://github.com/MicrosoftDocs/office-developer-msproject-xml-docs/blob/main/project-xml-data-interchange/assignment-elements-and-xml-structure.md): assignment fields such as `Work`, `Units`, `Cost`, `WorkContour` (how work is distributed across the assignment's duration), `BCWS`, `BCWP`, `ACWP` and `TimephasedData` | `file-format`, `resource-durations`, `baselines` |
| [TimephasedDataType Elements and XML Structure](https://github.com/MicrosoftDocs/office-developer-msproject-xml-docs/blob/main/project-xml-data-interchange/timephaseddatatype-elements-and-xml-structure.md) | `file-format`, `earned-value` |
| [Introduction to Project XML Data](https://github.com/MicrosoftDocs/office-developer-msproject-xml-docs/blob/main/project-xml-data-interchange/introduction-to-project-xml-data.md) | `file-format` |
| [Saving and Opening Projects in XML Format](https://github.com/MicrosoftDocs/office-developer-msproject-xml-docs/blob/main/project-xml-data-interchange/saving-and-opening-projects-in-xml-format.md) | `file-format` |
| [Changes in the Project 2007 XML Data Interchange Schema](https://github.com/MicrosoftDocs/office-developer-msproject-xml-docs/blob/main/project-xml-data-interchange/changes-in-the-project-2007-xml-data-interchange-schema.md) | `file-format` |

<a id="msp-vba-reference"></a>
#### Project VBA object model reference: scheduling options

Microsoft, Project VBA reference. Repository: <https://github.com/MicrosoftDocs/VBA-Docs>, folder `api/`. Terms: CC BY 4.0 for documentation (`LICENSE`) and MIT for code (`LICENSE-CODE`). Tags: listed per page. These pages name every option on Project's Schedule, Calculation and Calendar option pages as a parameter, which makes them a checklist of the choices Project lets a planner make.

| Page | Tags |
|---|---|
| [Application.OptionsSchedule method (Project)](https://github.com/MicrosoftDocs/VBA-Docs/blob/main/api/Project.Application.OptionsSchedule.md): for example `AutoSplit`, `HonorConstraints`, `CriticalSlack`, `TaskType`, `EffortDriven` | `out-of-sequence`, `constraints`, `float`, `resource-durations` |
| [Application.OptionsCalculation method (Project)](https://github.com/MicrosoftDocs/VBA-Docs/blob/main/api/Project.Application.OptionsCalculation.md): for example `MoveCompleted`, `MoveRemaining`, `CalcMultipleCriticalPaths`, `CalcInsProjLikeSummTask`, `EVMethod`, `EVBaseline` | `out-of-sequence`, `float`, `loe-summary`, `earned-value`, `baselines` |
| [Application.OptionsCalendar method (Project)](https://github.com/MicrosoftDocs/VBA-Docs/blob/main/api/Project.Application.OptionsCalendar.md) | `calendars` |

<a id="open-source-code-read-for-format-facts"></a>
## Open-source code, read for format facts

The `format-fact` class ([README.md](README.md#provenance-classes)): a file format's table, field and code names, encodings and units, read from open-source projects' code ([CONTRIBUTING.md, Clean room](../../CONTRIBUTING.md#clean-room)).

<a id="mpxj"></a>
#### MPXJ

MPXJ, a Java library that reads and writes project files. Repository: <https://github.com/joniles/mpxj>. Licence: LGPL-2.1; read for facts only. Tags: `file-format`. Facts read from it: the Primavera code lists in `org.mpxj.primavera` (for example duration types, constraint types, activity code scopes, total float types and rate sources), and the MS Project XML currency scale in `org.mpxj.mspdi.DatatypeConverter` (currency values are written as hundredths). Checked on 2026-11-23.

## Capability by source: standards and literature

`✓` means the entry in [Standards and literature](#standards-and-literature) points to the section that covers the capability.

| Source | relationships | constraints | calendars | float | out-of-sequence | loe-summary | resource-durations | baselines | earned-value | resource-leveling |
|---|---|---|---|---|---|---|---|---|---|---|
| [gao-sag](#gao-sag) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| [aace-10s-90](#aace-10s-90) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |  | ✓ |  | ✓ |
| [aace-49r-06](#aace-49r-06) |  | ✓ | ✓ | ✓ |  | ✓ |  |  |  | ✓ |
| [aace-92r-17](#aace-92r-17) |  |  |  | ✓ |  |  |  |  |  |  |
| [dcma-14pt](#dcma-14pt) | ✓ | ✓ |  | ✓ |  |  |  | ✓ | ✓ | ✓ |
| [ndia-paseg](#ndia-paseg) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| [dod-evmsig](#dod-evmsig) | ✓ |  |  | ✓ |  | ✓ |  | ✓ | ✓ |  |
| [kelley-walker-1959](#kelley-walker-1959) | ✓ |  |  | ✓ |  |  | ✓ |  |  |  |
| [fondahl-1961](#fondahl-1961) | ✓ |  | ✓ | ✓ |  |  | ✓ |  |  |  |
| [hendrickson-pmc](#hendrickson-pmc) | ✓ | ✓ | ✓ | ✓ |  |  | ✓ |  |  | ✓ |
| [nasa-smh](#nasa-smh) |  |  |  |  |  |  |  |  |  | ✓ |
| [pmi-scheduling-2011](#pmi-scheduling-2011) |  |  |  |  |  |  |  |  |  | ✓ |
| [aace-rp-catalogue](#aace-rp-catalogue) |  |  |  |  |  |  |  |  |  | ✓ |
| [aace-29r-03](#aace-29r-03) |  |  |  |  |  |  |  |  |  | ✓ |
| [aace-53r-06](#aace-53r-06) |  |  |  |  |  |  |  |  |  | ✓ |
| [aace-78r-13](#aace-78r-13) |  |  |  |  |  |  |  |  |  | ✓ |
| [sprecher-kolisch-drexl-1995](#sprecher-kolisch-drexl-1995) |  |  |  |  |  |  |  |  |  | ✓ |
| [kolisch-1996](#kolisch-1996) |  |  |  |  |  |  |  |  |  | ✓ |
| [kolisch-hartmann-1999](#kolisch-hartmann-1999) |  |  |  |  |  |  |  |  |  | ✓ |
| [hartmann-kolisch-2000](#hartmann-kolisch-2000) |  |  |  |  |  |  |  |  |  | ✓ |
| [kolisch-hartmann-2006](#kolisch-hartmann-2006) |  |  |  |  |  |  |  |  |  | ✓ |
| [hartmann-briskorn-2010](#hartmann-briskorn-2010) |  |  |  |  |  |  |  |  |  | ✓ |
| [lee-1975](#lee-1975) |  |  |  |  |  |  |  |  |  | ✓ |
| [kim-2003](#kim-2003) |  |  |  | ✓ |  |  |  |  |  | ✓ |
| [nisar-yamamoto-suzuki-2013](#nisar-yamamoto-suzuki-2013) |  |  |  | ✓ |  |  |  |  |  | ✓ |
| [kolisch-sprecher-1997](#kolisch-sprecher-1997) |  |  |  |  |  |  |  |  |  | ✓ |
| [psplib](#psplib) |  |  |  |  |  |  |  |  |  | ✓ |
| [wiest-1963](#wiest-1963) |  |  |  | ✓ |  |  |  |  |  | ✓ |
| [harris-pack-1989](#harris-pack-1989) |  |  |  |  |  |  |  |  |  | ✓ |
| [neumann-schwindt-zimmermann-2003-preview](#neumann-schwindt-zimmermann-2003-preview) |  |  |  |  |  |  |  |  |  | ✓ |
| [wikipedia-drag](#wikipedia-drag) | ✓ |  |  | ✓ |  |  |  |  |  |  |
| [lyaschenko-2024](#lyaschenko-2024) | ✓ |  | ✓ | ✓ |  |  |  |  |  | ✓ |
