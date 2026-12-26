# TF-045: Resource smoothing

How the `smoothed` value of TF-043's `leveling` option evens out each resource's daily demand inside float, with each project's finish held.

## Statement

1. **When it runs.** Smoothing runs when `leveling` is `smoothed`. TF-043's placement runs first as under `time_limited` (TF-043, items 1 to 15). Smoothing then moves work, and placement runs again from what it found (item 8). TF-043's items 4 and 16 to 27 run over the dates that placement gives: spans, the overload report, level float, resource links, leveled late dates, resource-aware total float and the resource critical path.
2. **What may move.** Smoothing may move an activity leveling may move (TF-043, item 2) that has remaining units on at least one resource, and that time-limited placement placed where it fit. An activity placed at its late start over a limit (TF-043, item 14) stays where it is, and so does all other work.
3. **The score.** Demand is the demand placed (TF-043, item 15), by resource and day, so spans add none. Each resource with demand at the start gets a scale: its highest limit (TF-043, item 10) on a day it has demand at the start, or, when it has no limit on any of those days, its highest daily demand at the start, each rounded to hundredths. A resource whose scale is zero isn't scored. The score is the sum, over every resource with a scale and every day, of the day's demand on the resource, rounded to hundredths, squared, divided by the square of the resource's scale. Scales are fixed before the first move.
4. **Candidates.** An activity's candidates are its current start, and the first working minute of each day of its leveling calendar (TF-043, item 9) at or after its earliest start and at or before its stop. Its earliest start is the one TF-043, item 7, gives it from the current dates of its predecessors. Its stop is its remaining late start from the plain CPM pass, where time-limited placement stops (TF-043, item 14).
5. **Candidates skipped.** A candidate other than the current start is skipped when, with the activity there and every other activity at its current dates:
   1. the activity doesn't fit (TF-043, item 12), with its own demand taken off the demand placed;
   2. its finish is after the latest leveled finish that time-limited placement gave its project's activities other than spans;
   3. a successor leveling may move, through a relationship the passes use or a link between projects opened together (TF-043, items 5 and 19), would get an earliest start (TF-043, item 7) later than its current start, or a finish from that earliest start later than its current finish;
   4. a successor leveling may not move would get dates other than its current ones from TF-043, item 3.
6. **Order and ties.** Each sweep lists the activities smoothing may move by current start, then activity ID, and visits them in reverse. For each, the candidate with the lowest score wins. Scores within one part in 10¹² of the starting score are equal. On a tie the current start wins, and among other tied candidates the latest start wins. The activity moves only when the winner lowers the score by at least one part in 10⁴ of the starting score.
7. **Stopping.** Sweeps repeat until one makes no move, or until 100 sweeps have run. The leveling report gives the number of sweeps, the number of activities moved, and whether it stopped at 100.
8. **Placement again.** TF-043's placement runs again as under `time_limited`, with each activity smoothing moved held at or after its smoothed start: its search starts at the later of its earliest start and its smoothed start. An activity that goes at its smoothed start, later than its earliest start read on its leveling calendar, records that smoothing moved it there (TF-043, item 18): the start time-limited placement gave it, and the resource whose part of the score its last move lowered most, the lowest resource ID on a tie. Placement finds no resource links into it (TF-043, item 22), since a resource didn't delay it. Every other start and finish records its cause as TF-043, item 18, says.
9. **What placing again must keep.** Smoothing is dropped, the time-limited dates stand and the report says smoothing was dropped, when placing again does any of these: gives any project a later latest leveled finish, with its span activities measured over the leveled dates; puts a resource over its limit on a day it was within it, or further over on a day it was already over; places over a limit (TF-043, item 14) work that time-limited placement placed where it fit; moves work that time-limited placement placed over a limit; or leaves demand less even than time-limited placement did, by item 3's score with the scales time-limited placement's demand gives.
10. **Projects opened together.** The projects opened together are smoothed as one network with one pool of resources (TF-043, item 19). The score covers every resource of the pool, and sweeps list activities from every project.
11. **Files.** Smoothed dates are leveled dates, and like them aren't written into files (TF-043, item 20).

## Options

None. Smoothing is the `smoothed` value of TF-043's `leveling` option.

## Sources

- `standard`: [AACE 10S-90](sources.md#aace-10s-90), RESOURCE SMOOTHING: resource smoothing adjusts work inside float, with the finish held, to even out the resource profile. Items 1, 2 and 9.
- `standard`: [Lee](sources.md#lee-1975), Appendix, pp. 28–29, restating Burgess and Killebrew: the sum of squared daily demand as the measure, visits in reverse precedence-feasible order, the latest position on a tie, and sweeps repeated until none improves. Items 3, 4 and 6.
- `standard`: [Lee](sources.md#lee-1975), §§I.C–II, pp. 8–15: several resources weighed together, and moves to earlier positions as well as later ones. Items 3 and 4.
- `standard`: [Harris](sources.md#harris-pack-1989), pp. 2, 5–14: another method, which builds a base histogram from critical work and places the rest by scores; recorded under Rationale.
- `own-choice`: items 2 (what stays), 3 (the fixed horizon, the scales and hundredths), 4 (day starts as candidates), 5 (the window through current dates, and the hard limit), 6 (the order before the reverse visit, the tolerance and the threshold), 7 (the cap of 100), 8 (placement again, and the cause), 9, 10 and 11. The reasoning is under Rationale.

## Rationale

The proposal on [#81](https://github.com/ijd5004/totalfloat/issues/81) sets out the choices; the maintainer hasn't yet accepted them, and this rule takes the option it recommends for each.

- **Objective and horizon.** Total demand is fixed, since durations and units don't change, so a lower sum of squares means a flatter profile. The score adds every day with demand; days with none add nothing, and no move can take work past the finish (item 5.2), so this is the score over a fixed horizon from the data date to the finish. Lee's extension scores deviations over each resource's own span of use, which also penalizes gaps inside the span; it is the alternative, and it makes the horizon move with each move.
- **Weights.** Dividing by the square of a resource's scale puts crews and equipment of different sizes on one scale, as Lee's weights do. The limit is the natural size of a limited resource. Fixing scales before the first move keeps the score the same function through every sweep, so the result can be repeated. Per-resource weights a user sets are a later option.
- **Both directions.** Burgess and Killebrew try only later positions; Lee adds earlier ones. Smoothing starts from time-limited dates, where work sits as early as it fits, so later moves do most of the work, and earlier moves let a later sweep undo an early move that a later one made worse.
- **The hard limit.** A lower sum of squares doesn't by itself respect a limit (survey §5). Item 5.1 keeps every move within TF-043's fit, so smoothing never adds an overload; work time-limited placement put over a limit stays (item 2).
- **The window.** Bounding each move by its neighbours' current dates, and by the time-limited stop, keeps every relationship and lag satisfied without moving other work, and the finish check (item 5.2) holds each project's finish. A move can still free room that lets another activity move in a later visit.
- **Placement again.** Running TF-043's placement again from the smoothed starts gives every date its cause, resource links and the profile by the same rules as any leveled date, so `explain`, the overload report and the leveled late dates read smoothed dates the way they read leveled ones. Placement in rank order can, rarely, put work elsewhere than the sweeps did: an activity smoothing didn't move can fit earlier once others have moved, and take room another needed. Item 9 then keeps the time-limited result, so smoothing never moves a finish or puts more work over a limit.
- **Order, ties and stopping.** Every tie is settled, so two runs give the same dates. The threshold makes each move lower the score by a fixed amount, so the sweeps end; the cap guards against a long tail of small moves. Lee's retry with other precedence-feasible lists is left out: it adds search without a stated rule for which list to try.
- **Harris's PACK** needs more of our own choices: it leaves remaining ties arbitrary and gives no capacity rule, and its text carries no open licence (survey §5). It is the alternative to Burgess and Killebrew.

## Tests

- `crates/engine/src/level/smooth_tests.rs`: a peak of two activities on one resource evened out, with the finish held (items 3, 4 and 6); a tie kept at the current start (item 6); a move that would break a limit skipped (item 5.1); a successor that bounds a move (item 5.3); the cause and the report (items 7 and 8); and a property test that on random networks every relationship holds on smoothed dates, no project's finish is later than under time-limited leveling, and no activity is over a limit that wasn't under time-limited leveling (items 5 and 9).
- `crates/cli/tests/corpus_leveling.rs`: with `$TOTALFLOAT_CORPUS` set, every corpus project with resource limits smooths, with no project's leveled finish later than under time-limited leveling.

## Differences

None known.
