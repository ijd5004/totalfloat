# Resource leveling: public literature and standards

A survey for [the resource-leveling rule proposal, #64](https://github.com/ijd5004/totalfloat/issues/64). Nothing in this page chooses TotalFloat's method, defaults or options. It records published alternatives and gaps in the reading. Calculation rules will be proposed and accepted separately.

Reviewed on 2026-11-29. [Rule sources](sources.md) identifies editions, access terms and the passages read. Working-paper and manuscript page numbers belong to those versions. Commercial scheduling products' behavior, output and settings are outside this review. [The open-source scheduler survey](open-source-schedulers.md) is a separate investigation.

## Summary

The literature provides two broad problems: finding a feasible schedule under capacity limits, usually minimizing completion time; and improving the resource profile while holding a completion bound. “Leveling” can mean either. A rule needs to name its objective, finish bound and response to infeasibility before its results can be assessed.

The classic serial and parallel schedule generation schemes are well documented. Their published comparisons depend on priorities, instance structure and search budget. Their basic models assume fixed durations, uninterrupted activities, zero-lag FS links and constant renewable resources. Calendars, generalized relationships, progress and multiple projects need explicit extensions. These limits are material when applying research results to construction schedules. Sources: [Kolisch](sources.md#kolisch-1996), [Hartmann and Kolisch](sources.md#hartmann-kolisch-2000), [Hartmann and Briskorn](sources.md#hartmann-briskorn-2010).

## 1. Terms and objectives

| Source | Meaning in the passages read |
|---|---|
| [GAO](sources.md#gao-sag), pp. 57–61, 86–87 | Leveling adjusts starts or assignments to availability and smooths demand. It can extend completion. Allocation includes assigning available resources to activities. |
| [AACE 10S-90](sources.md#aace-10s-90), named glossary entries | Leveling covers resource-driven decisions broadly. Resource smoothing stays inside float and holds completion. Resource-limited scheduling honors capacity; time-limited scheduling may exceed it when late start is reached. Its separate **SMOOTHING** entry describes reducing capacity excess in time-limited scheduling. These definitions differ within the same glossary. |
| [PASEG](sources.md#ndia-paseg), §13.4, pp. 235–237 | Distinguishes achievable demand within crew availability from efficient demand without peaks, valleys and idle gaps; describes leveling and subsequent crew sequencing. |
| [NASA](sources.md#nasa-smh), Rev. 2, pp. 131–134 | Defines leveling through even demand within logic/constraints; automated leveling also addresses over-allocation. |
| [PMI scheduling standard](sources.md#pmi-scheduling-2011), second ed., pp. 32, 130 | Leveling includes reducing over-allocation or demand fluctuation; its resource-limited schedule reflects availability. |
| [Lee](sources.md#lee-1975), §I.B, p. 7 | “Resource leveling over minimum project duration” fixes completion and adjusts slack activities to improve the profile. |
| [Kolisch](sources.md#kolisch-1996), §2 | RCPSP minimizes makespan under precedence and capacity limits. [Hartmann and Briskorn](sources.md#hartmann-briskorn-2010), §5.4, also describe deadline-bounded profile objectives. |

A capacity-feasible schedule can have a fluctuating profile. A smoother profile can still exceed a capacity. Those are separate properties to measure. A fixed-finish option also needs a declared response when both finish and capacity cannot be met: report infeasibility, relax the finish, or explicitly report allowed capacity excess. The AACE entries above provide examples of different policies; this survey selects none.

## 2. Serial schedule generation under limits

**Method and input.** Start with a partial schedule, a precedence network, durations, resource demands/capacities and a priority rule or precedence-feasible activity list. Select an unscheduled activity whose predecessors have already been placed. Put it at its earliest feasible position, checking every required resource across its duration; repeat. A later selection can occupy an earlier gap. “Serial” describes placing activities one at a time; the finished schedule can contain concurrent work. [Kolisch](sources.md#kolisch-1996), §3.1, pp. 3–4.

**Result and open questions.** In the basic model the result is active: no activity can move earlier while other activities keep their dates. Some active schedule is optimal for a regular objective, which cannot improve when any finish is delayed. One list or one priority pass has no optimality guarantee. This result does not establish the same property for arbitrary calendars or maximum lags. [Sprecher, Kolisch and Drexl](sources.md#sprecher-kolisch-drexl-1995), §§3–4; [Kolisch and Hartmann](sources.md#kolisch-hartmann-1999), §7.2.1.

**Repeatability and comparisons.** Fixed selection, ties and feasibility-search order make a pass repeatable. Kolisch's 308-instance study favored parallel single-pass scheduling. Larger samples benefited serial scheduling; the later [2000 comparison](sources.md#hartmann-kolisch-2000), §3.2, also found size-dependent results. These are benchmark findings and do not rank the schemes universally.

## 3. Parallel schedule generation under limits

**Method and input.** Use the same basic inputs and advance a schedule clock. Among activities whose predecessors have finished, start a highest-priority activity that fits remaining capacity. Recompute eligibility and continue at that time until no more fit; advance to the next active finish event. Activities already underway retain their resources. This is time-incremental scheduling; it does not require parallel computing. [Kolisch](sources.md#kolisch-1996), §3.2, pp. 4–5.

**Result and open questions.** The basic scheme generates non-delay schedules. Formally, even an individual unit-time portion of work cannot move earlier while all other portions retain their times. This is a stricter condition than being active; the non-delay set can exclude every optimum. That unit-time construction defines the schedule class and does not authorize preemption in the algorithm. [Sprecher, Kolisch and Drexl](sources.md#sprecher-kolisch-drexl-1995), §§3–4, pp. 7–12.

**Repeatability and comparisons.** Fixed event order and ties make the basic pass repeatable. The [2006 comparison](sources.md#kolisch-hartmann-2006), §3.2.2, found neither scheme consistently superior and favored using both in search. Its comparison includes many passes and improvement procedures. It does not establish that one deterministic pass is optimal.

With capacity that falls during an activity, checking availability only at its start is insufficient. Release dates and calendar openings also introduce events beyond activity completions. These are implications for an extension; the basic parallel scheme's proof assumes constant capacity.

## 4. Priority rules and ties

A scheme defines when placement occurs; a priority rule defines which eligible activity is selected. The [1999 classification](sources.md#kolisch-hartmann-1999), §7.3.1, distinguishes static priorities from values recomputed as the partial schedule changes.

| Rule or guidance | Selection and evidence |
|---|---|
| Latest start (LST), latest finish (LFT) | Smallest late start or finish first. Both led the six-rule comparison in [Kolisch](sources.md#kolisch-1996), Table 1 and §5.2. |
| Minimum slack / least total float | Smallest slack first. Kolisch's MSLK recomputes resource-feasible early finish; substituting initial CPM float changes the rule. In his parallel scheme MSLK and LST select alike. |
| Most total successors (MTS) | Largest count of direct and indirect successors first. Ranked behind LST/LFT in that experiment. |
| Positional weight / resource-weighted priorities | Combine downstream work or resource demand with network information. They did less well in that particular experiment; no general dominance follows. |
| Free-float guidance | [GAO](sources.md#gao-sag), pp. 58, 62, 96, advises first delaying activities with most free float and fewest resources. This guidance chooses which activity to defer. The RCPSP priorities above choose which activity to place next. |
| Resource-by-resource late-start heuristic | [Hendrickson](sources.md#hendrickson-pmc), §10.9, Table 10-14, delays the competing activity with greatest late start and handles important resources first. Resource order matters; the text identifies myopia and stale late starts. |

Kolisch breaks equal values by smallest activity label. [Kim](sources.md#kim-2003), §3.2.2, pp. 31–32, gives a precedence-feasible order followed by smaller LST, shorter duration, smaller TF and smaller ID. Hendrickson does not complete the tie rule. The literature offers complete deterministic orders, but it supplies no universal order for TotalFloat's IDs, project priorities or protected activities.

## 5. Leveling inside float

### Burgess–Killebrew procedure, as restated by Lee

**Evidence and input.** The original 1962 paper was not obtained. [Lee](sources.md#lee-1975), Appendix, pp. 28–29, restates the procedure through Moder and Phillips's 1970 book. It takes early dates, slack, durations, resource requirements and a precedence-feasible ordering, with completion fixed.

**Method.** Starting at the end of the activity list, try later positions for each slack activity and choose the position minimizing the sum of squared period demands. Prefer the latest on a tie. Repeat reverse-order sweeps until no improvement; optionally retry with another precedence-feasible list. This explores the profile within the permitted slack.

**Limits and repeatability.** A fixed list and stopping rule are repeatable; alternate list selection also needs specification. A lower squared-demand score does not guarantee a hard capacity limit. This heuristic can settle at a local optimum. Lee discusses missed improvements requiring several activities to move together; no general performance guarantee is established.

### Lee's multi-resource extension

Lee, §§I.C–II, pp. 8–15, scores squared deviations over each resource's period of use, optionally weighted, and adds leftward moves. The objective can penalize gaps within a resource's use span. Results depend on weights and accepted trade-offs between resources. Fixed inputs, order and ties permit repeatability. These are fixed-duration, uninterrupted models; splitting and relaxing completion are proposed extensions. Lee gives worked examples and limitations; no benchmark comparison establishing superiority was found in the passages read.

### Harris's PACK, 1989 text

[Harris](sources.md#harris-pack-1989), pp. 2, 5–14, takes CPM dates/float, durations, resource rates and sequence steps. It builds a base histogram from unavoidable work, then places noncritical activities using histogram scores and neighbor penalties within a fixed finish. Durations and demands stay constant; splitting is excluded. Remaining activity ties need a deterministic rule. Calendar composition and hard-capacity enforcement remain open. The worked example, pp. 15–20, supplies no general performance comparison.

## 6. Splitting: stop and resume

The base RCPSP forbids interruption. [Hartmann and Briskorn](sources.md#hartmann-briskorn-2010), §2.1, p. 3, distinguish preemption at integer work units, a bounded number of interruptions, arbitrary-time interruption and breaks caused only by calendars or resource vacations. The survey points to Bianco et al., Demeulemeester and Herroelen, Franck et al., and Buddhakulsomsiri and Kim; their original algorithms were not read.

These variants require interruption eligibility and rules for pieces, demand, restart and completion. Calendar breaks and a discretionary reassignment of a crew are different events. [AACE](sources.md#aace-10s-90), SPLITTING and SPLITTABLE ACTIVITY, provides terminology. No read source provides a complete splitting policy for started construction activities, setup costs and TotalFloat's progress model. Repeatability depends on fully specified piece selection and tie rules; permitting splitting alone determines no algorithm.

## 7. Relationships, lags and date constraints

[Hartmann and Briskorn](sources.md#hartmann-briskorn-2010), §§3.1–3.3, pp. 6–7, covers all four endpoint relationships with minimum lags, maximum lags, release dates and deadlines. For fixed durations the endpoint inequalities can be transformed; its warning about multiple modes matters because durations can change. A maximum lag bounds how late a successor may occur; it can make an instance infeasible and require reconsidering earlier placements. A simple forward greedy pass is insufficient as a general feasibility method for that model.

The classic SGS papers do not supply rules for all of these extensions. [Kim](sources.md#kim-2003), §2.1, p. 7, includes FS/SS/FF/SF and signed lags in the dissertation's model, with splitting excluded. That establishes a relevant broader model; it does not establish behavior for every date constraint.

The guides differ on encoding availability. GAO, p. 38, warns about using constraints or logic to allocate resources. PASEG, §§5.5 and 6.2, permits documented early-date constraints and cautions against resource logic; its construction section also permits documented crew sequencing after leveling. NASA, Rev. 2, p. 105, prefers resource calendars/assignments for equipment downtime. Their guidance supports documenting resource-driven restrictions separately; it supplies no single required representation.

## 8. Limits, calendars and several simultaneous resources

Basic RCPSP scheduling checks the demands of every required renewable resource together. Leveling each resource independently can undo an earlier allocation. Hendrickson's resource-by-resource procedure, §10.9, is a published alternative with an explicit warning about those trade-offs.

[Hartmann and Briskorn](sources.md#hartmann-briskorn-2010), §4.6, p. 11, models capacity as resource-by-time values; §2.2 also covers demand that varies during an activity. Its calendar discussion permits specified calendar breaks. These are extensions to constant capacity and constant demand, with their own feasibility checks.

PASEG, §5.10, and NASA, Rev. 2, pp. 107, 126–130, require attention to resource calendars and availability. Kim's chapter 4 extends RCPM to multiple activity calendars. None of these passages defines a universal intersection/union rule for an activity using several distinct resource calendars. That remains a design gap, and #64 explicitly excludes the separate multi-calendar resource-dependent limitation.

## 9. Float and the critical path after leveling

A backward pass over only technological links can overlook the resource hand-off that sets a successor's start. [Kim](sources.md#kim-2003), §§1.2 and 2.3, calls the resulting excess flexibility phantom float. Ordinary CPM float needs a clearly stated basis after leveling.

| Published approach | Meaning and limitations |
|---|---|
| [AACE](sources.md#aace-10s-90), LEVEL FLOAT; [PMI](sources.md#pmi-scheduling-2011), glossary, p. 130 | Compare the resource-scheduled finish with the CPM late finish. This reports consumption against a CPM reference; it does not prove that the remaining gap is resource-feasible. |
| [Wiest's thesis](sources.md#wiest-1963), chapter 3, pp. 37–50 | Derive slack from selected resource-feasible left- and right-shifted schedules. Values depend on those choices; a critical sequence can contain resource hand-offs. Final journal versions were not read. |
| [Kim's RCPM](sources.md#kim-2003), §§3.1–3.2 | Record resource dependencies during serial scheduling, run a backward pass including them, and seek additional dependencies. Float is conditional on that sequence and link construction. |
| [Nisar, Yamamoto and Suzuki](sources.md#nisar-yamamoto-suzuki-2013), §§2–3 | Use reverse resource scheduling to obtain late dates and derive resource links. The stated method covers a single resource and FS logic. |

Repeatable resource-aware float requires defined forward/reverse orders, ties and dependency construction. These sources supply models and examples; they establish no universal float definition.

Kim, §8.3.1–8.3.3, pp. 144–148, explains shared float, imperfect link selection and the update trade-off: keeping links stabilizes a sequence but can constrain future work; removing them permits a different sequence. Wiest, pp. 57–59, also shows that time-varying availability can prevent a continuous activity critical sequence from existing. Added resource links therefore need provenance and a lifecycle. Their dates and float describe a particular allocation. Showing flexibility across other allocations needs further evidence. GAO, pp. 77, 86–87, also warns that the resource-driven critical sequence can differ from the logic-only path.

## 10. Several projects sharing resources

[Hartmann and Briskorn](sources.md#hartmann-briskorn-2010), §§6.1–6.2, pp. 16–17, describes combining project networks under a common source/sink with one resource pool. This lets a single-project method schedule the combined network. Published objectives include overall completion, weighted project tardiness and mean project duration; they can favor different projects. The survey identifies Kurtulus and Davis's total-delay objective, but that original paper was not read.

A reproducible implementation must specify project weights, releases, deadlines and cross-project ties as well as activity priorities. No read source identifies one universally preferred project order. The basic single-project comparisons do not settle fairness or business priority between construction projects.

## 11. Improvement, exact methods and metaheuristics

**Forward-backward improvement.** Given a feasible schedule, shift work to later feasible positions, then back to earlier ones, using the resulting order to seek a shorter schedule. [Kolisch and Hartmann](sources.md#kolisch-hartmann-2006), §2.4, describes this and double justification; the original Valls et al. paper was not read. Defined ordering, ties, pass limits and termination make the shifts reproducible. Randomly generated starting schedules require a fixed random stream. Each additional pass increases cost; a bare instruction to “improve until done” supplies no time bound.

**Branch and bound / exact methods.** Enumerate candidate decisions and prune with feasibility or objective bounds. The read surveys describe this family and the NP-hard basic problem: [Kolisch](sources.md#kolisch-1996), §2; [Kolisch and Hartmann](sources.md#kolisch-hartmann-1999), §7.1. A complete search can prove optimality. A truncated search returns an incumbent and any proven bound. Fixed branching/ties and deterministic limits permit repeatability; worst-case search grows combinatorially. None of the read passages supports a practical exact-solver time bound for construction-scale networks.

**Metaheuristics.** Genetic algorithms, tabu search, simulated annealing and related methods search activity orders or other representations, decoding candidates through an SGS. The [2000 evaluation](sources.md#hartmann-kolisch-2000), §§2–3, and [2006 update](sources.md#kolisch-hartmann-2006), §3, compare these methods. Many use randomness; reproducibility needs a specified generator, seed, ordering and search budget. Cost grows with candidates and decoder work, without an optimality guarantee. The [1999 classification](sources.md#kolisch-hartmann-1999), §7.2, gives O(n²K) for its basic event-based SGS implementations; a time-slot/calendar implementation can have additional horizon cost.

The 2006 study evaluates 1,000, 5,000 and 50,000 generated schedules. It measures J30 against optima and J60/J120 against critical-path lower bounds, which may be unattainable under resource limits. Activity-list methods performed well in the 2000 experiment; many leading 2006 procedures included improvement passes. Those percentages have different denominators. Its improvements and rankings apply to that experiment; elapsed-time promises for TotalFloat need separate measurements.

## 12. Test instances and terms

| Collection | Coverage and limits | Access and results |
|---|---|---|
| [PSPLIB base single-/multi-mode sets](sources.md#kolisch-sprecher-1997), §§2–4; [site](sources.md#psplib) | Synthetic integer-duration networks. Base single-mode sets have zero-lag FS logic, constant capacity, no calendar model and no preemption. Useful for basic feasibility and makespan comparisons. | Free download; library invites algorithm evaluation and contribution. No general redistribution licence found. Separates proven optima, best-known feasible results and lower bounds. |
| [PSPLIB time-varying families](sources.md#psplib), New instances | Capacity/request variation extends J30/J120. This is a separate family; the base sets do not test calendar composition. | Public download page; underlying papers/instance terms require a separate check before reuse. |
| [RCPSP/max pointers](sources.md#psplib), Data families; [Hartmann and Briskorn](sources.md#hartmann-briskorn-2010), §7 | Minimum/maximum-lag generators and external collections. | The index links were read. Destination datasets and their licences were not audited. No claim of splitting/calendar coverage is made. |

No downloaded instances are committed here. The base benchmarks leave important gaps: actual progress, protected activities, calendar boundaries, infeasible capacity demands and explanations of resource-driven dates. This is an assessment of their stated models; it proposes no test suite or engine change in this issue.

## 13. What the standards ask for

| Standard or guide | Passages read and conclusion |
|---|---|
| [GAO-16-89G](sources.md#gao-sag) | Best Practice 3, pp. 57–61: supported resource detail, use float where possible, document delays and review availability at updates. Best Practice 6, pp. 86–87: analyze the resource-driven sequence. No SGS or complete tie order specified. |
| [NDIA PASEG 5.0](sources.md#ndia-paseg) | §§6.2 and 13.4, pp. 81–84, 235–237: achievable allocations, resource histograms, manual review, documented crew sequencing. General and construction guidance differ on introducing resource links. No complete automatic method specified. |
| [AACE 10S-90](sources.md#aace-10s-90) | Term entries distinguish objectives and define dates, float and splitting. A glossary supplies no algorithm. The HTML edition read is February 18, 2026. |
| [AACE RP catalogue](sources.md#aace-rp-catalogue) and samples | [29R-03](sources.md#aace-29r-03) lists leveling/smoothing under critical-path alteration; [53R-06](sources.md#aace-53r-06) and [78R-13](sources.md#aace-78r-13) list leveled schedule review. Full sections unread. [49R-06](sources.md#aace-49r-06), sample pp. 1–2, defines then excludes resource critical paths. |
| PMI PMBOK Guide | Body not obtained. The sixth-edition resource-optimization passage remains in **Not read**; this review makes no claim about its content or later editions. |
| [PMI Practice Standard for Scheduling](sources.md#pmi-scheduling-2011), second edition | §3.2.6, pp. 31–32: choose and review leveling settings, assess the whole allocation and the capacity/finish trade-off. §3.4.3, p. 36, excludes LOE from leveling. Third-edition body unread. |
| [NASA Schedule Management Handbook](sources.md#nasa-smh) | 2010 §5.6.2, p. 44; Rev. 2 (2024), pp. 131–134: review leveling results, respect logic/constraints and analyze before baseline approval. Rev. 2 warns about hidden changes and recommends validating small portions. No complete priority policy specified. |

The additional DCMA 14-point pamphlet already in [sources.md](sources.md#dcma-14pt), §4.10, p. 28, checks resource loading; the resource-leveling review found no leveling procedure there. A loading check does not demonstrate capacity feasibility.

## 14. Options for the nine decisions in #64

These are alternatives for the proposal. No row is an accepted rule.

| #64 point | Published alternatives and remaining choice | Sources |
|---|---|---|
| 1. What may move | Basic models have fixed durations and no actual-progress state; PMI excludes LOE. GAO advises detailed schedules. Started work, mandatory-date conflict handling, summaries and milestone eligibility need an explicit TotalFloat policy. | [PMI](sources.md#pmi-scheduling-2011), p. 36; [GAO](sources.md#gao-sag), pp. 60–61; [Kolisch](sources.md#kolisch-1996), §2 |
| 2. Order | LST/LFT/slack/successor priorities; static or recomputed values; smallest label as a final tie. Deferral by most free float is another policy. No universal project/activity ID order is prescribed. | [Kolisch](sources.md#kolisch-1996), §§3, 5; [GAO](sources.md#gao-sag), pp. 58, 62; [Kim](sources.md#kim-2003), pp. 31–32 |
| 3. Method | Serial placement, parallel dispatch, multiple passes and improvement. Basic schedule-class guarantees have stated model limits. | [Sprecher et al.](sources.md#sprecher-kolisch-drexl-1995), §§3–4; [Kolisch](sources.md#kolisch-1996), §§3–4 |
| 4. Finish | Strict capacity with a movable finish; fixed finish and smoothing within float; time-limited scheduling with explicit capacity excess. Infeasibility handling must be named. | [AACE](sources.md#aace-10s-90), scheduling entries; [Lee](sources.md#lee-1975), Appendix; [Harris](sources.md#harris-pack-1989), p. 2 |
| 5. Splitting | No preemption, general preemption, bounded interruptions, or calendar-only breaks. Started-work and restart rules remain open. | [Hartmann and Briskorn](sources.md#hartmann-briskorn-2010), §2.1; [AACE](sources.md#aace-10s-90), SPLITTING |
| 6. Limits and calendars | Joint checks of all required resources; constant or time-varying capacity; calendar-aware extensions. No universal rule for combining all resource calendars was found. | [Kolisch](sources.md#kolisch-1996), §2; [Hartmann and Briskorn](sources.md#hartmann-briskorn-2010), §4.6; [NASA](sources.md#nasa-smh), pp. 107, 126–130 |
| 7. Results and explanation | Separate leveled dates; float against CPM late dates; resource-aware backward passes or reversed scheduling. Record binding resource dependencies and whether they survive updates. Storage/API choices are TotalFloat design work. | [AACE](sources.md#aace-10s-90), LEVEL FLOAT; [Kim](sources.md#kim-2003), §3.2, §8.3; [Nisar et al.](sources.md#nisar-yamamoto-suzuki-2013), §3 |
| 8. Settings and XER facts | Literature supplies objective, priority, tie, splitting and search-budget alternatives. XER setting fields were outside this review; point 8 still requires separate format-fact evidence. | [Kolisch and Hartmann](sources.md#kolisch-hartmann-1999), §§7.2–7.3; [2006 update](sources.md#kolisch-hartmann-2006), §3 |
| 9. Scope of claim | Published comparisons are model- and instance-dependent. Choose a documented TotalFloat method and state its supported model and evidence. Cross-product date equivalence has no support in this review. | [2000 evaluation](sources.md#hartmann-kolisch-2000), §3; [2006 update](sources.md#kolisch-hartmann-2006), §3; [Hendrickson](sources.md#hendrickson-pmc), §10.9 |

## Not read

These bodies were not obtained. They supply no procedural claims in this page. Related manuscripts and secondary accounts are identified in the source register. The expected coverage below says why a copy would help. It records no finding about an unread body's content. Bibliographic records and access links were opened on 2026-11-29; blocked or subscription responses do not establish full-text access.

| Publication | How to obtain it; expected contribution |
|---|---|
| Burgess, A. R.; Killebrew, J. B. (1962). “Variation in Activity Level on a Cyclic Arrow Diagram.” *Journal of Industrial Engineering* 13(2), 76–83. | Library/back issue. Lee's bibliography gives “Cyclic”; #65 uses “Cyclical”. The original title page remains unverified. Only Lee's indirect restatement of the smoothing procedure was read. |
| Kelley, J. E., Jr. (1963). “The Critical-Path Method: Resources Planning and Scheduling.” In J. F. Muth and G. L. Thompson (eds.), *Industrial Scheduling*, Prentice-Hall, pp. 347–365. | Library copy of the edited book. Original schedule-generation account; later sources provide the schemes read here. |
| Wiest, J. D. (1964). “Some Properties of Schedules for Large Projects with Limited Resources.” *Operations Research* 12(3), 395–418. | [Publisher/library](https://doi.org/10.1287/opre.12.3.395). Schedule classes, resource slack and critical sequences. |
| Wiest, J. D. (1967). “A Heuristic Model for Scheduling Large Projects with Limited Resources.” *Management Science* 13(6), B359–B377. | [Publisher/library](https://doi.org/10.1287/mnsc.13.6.B359). Priority/sampling heuristic and original experiments. |
| Davis, E. W.; Patterson, J. H. (1975). “A Comparison of Heuristic and Optimum Solutions in Resource-Constrained Project Scheduling.” *Management Science* 21(8), 944–955. | [Publisher/library](https://doi.org/10.1287/mnsc.21.8.944). Early comparison against optima; later comparisons were read directly. |
| Kurtulus, I. S.; Davis, E. W. (1982). “Multi-Project Scheduling: Categorization of Heuristic Rules Performance.” *Management Science* 28(2), 161–172. | [Publisher/library](https://doi.org/10.1287/mnsc.28.2.161). Original multi-project heuristic comparison. |
| Harris, R. B. (1990). “Packing Method for Resource Leveling (PACK).” *Journal of Construction Engineering and Management* 116(2), 331–350. | [ASCE/library](https://doi.org/10.1061/(ASCE)0733-9364(1990)116:2(331)). Final journal body unread; the [1989 text](sources.md#harris-pack-1989) was read. Harris's *Precedence and Arrow Networking Techniques for Construction* (1978, Wiley), a related minimum-moment reference, also needs a library copy. |
| Brucker, P.; Drexl, A.; Möhring, R.; Neumann, K.; Pesch, E. (1999). “Resource-Constrained Project Scheduling: Notation, Classification, Models, and Methods.” *European Journal of Operational Research* 112(1), 3–41. | [Publisher/library](https://doi.org/10.1016/S0377-2217(98)00204-5). Foundational model taxonomy and exact methods; later surveys point to it. |
| Kim, K.; de la Garza, J. M. (2003). “Phantom Float.” *Journal of Construction Engineering and Management* 129(5), 507–517. | [ASCE/library](https://doi.org/10.1061/(ASCE)0733-9364(2003)129:5(507)). Original journal treatment; Kim's separate dissertation was read. |
| Valls, V.; Ballestín, F.; Quintanilla, S. (2005). “Justification and RCPSP: A Technique That Pays.” *European Journal of Operational Research* 165(2), 375–386. | [Publisher/library](https://doi.org/10.1016/j.ejor.2004.04.008). Original double-justification procedure; the 2006 survey's account was read. |
| Moder, J. J.; Phillips, C. R.; Davis, E. W. (1983). *Project Management with CPM, PERT and Precedence Diagramming*. 3rd ed., Van Nostrand Reinhold. | Library/purchase. Textbook resource heuristics and assumptions. Lee cites the separate 1970 Moder–Phillips edition, which was also not read. |
| Demeulemeester, E. L.; Herroelen, W. S. (2002). *Project Scheduling: A Research Handbook*. Kluwer. | [Publisher/library](https://doi.org/10.1007/b101924). Exact scheduling and heuristic theory. |
| Neumann, K.; Schwindt, C.; Zimmermann, J. (2003). *Project Scheduling with Time Windows and Scarce Resources*. 2nd ed., Springer. | [Publisher/library](https://doi.org/10.1007/978-3-540-24800-2). Technical chapters unread. The [front-matter entry](sources.md#neumann-schwindt-zimmermann-2003-preview) identifies relevant sections without establishing their procedures. |
| Project Management Institute (2017). *A Guide to the Project Management Body of Knowledge (PMBOK Guide)*. 6th ed. | [Publisher record](https://www.pmi.org/shop/p-/book/a-guide-to-the-project-management-body-of-knowledge-%28pmbok-guide%29-%E2%80%94-sixth-edition-and-agile-practice-guide-%28english%29/00101602400), library/licensed copy. Resource-optimization techniques are the requested passage. No later edition's body was read. |
| Project Management Institute (2019). *Practice Standard for Scheduling*. 3rd ed. | [Publisher](https://www.pmi.org/standards/scheduling-third-edition/), purchase/member/library access. Later scheduling guidance; this review instead read the publisher-hosted 2011 second edition. |
| AACE International: 29R-03 (2011), *Forensic Schedule Analysis*; 53R-06 (2008), *Schedule Update Review*; 78R-13 (2014), *Original Baseline Schedule Review*. | [Catalogue](sources.md#aace-rp-catalogue), member access or purchase. Only public sample contents were read; obtain the resource-leveling sections. |

Every starting point in #65 appears above or has a [source-register entry](sources.md) identifying the copy read: GAO, PASEG, AACE terminology, NASA, Hendrickson, Sprecher/Kolisch/Drexl, Kolisch, Kolisch/Sprecher, Kolisch/Hartmann and Hartmann/Briskorn. Final journal versions were not substituted silently for working papers. The missing bodies leave gaps in exact extensions and original multi-project priority comparisons. PACK now has direct evidence from the separately identified 1989 text; the 1990 journal version remains unread.
