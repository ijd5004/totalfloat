//! Attribute an edit batch using the same calculation and validation as a dry run.

use std::collections::{BTreeMap, BTreeSet};

use totalfloat_edit::{Edit, Name};
use totalfloat_model::{ProjectId, Relationship, Schedule};

use super::rank::{self, Alone, MilestoneEffect, Ranking, Subject, Withheld};
use super::replay::Kind;
use super::{
    Endpoint, Measurement, Milestone, Options, ProjectAttribution, Report, SCHEMA, Step, calendar,
    stored_finish,
};
use crate::edit::{self, Preview, PreviewScope};
use crate::error::CliError;
use crate::loaded::Loaded;

pub(crate) fn report(
    file: &str,
    loaded: &Loaded,
    batch: (&[Edit], &[String]),
    editing: edit::Options<'_>,
    milestones: &[String],
    ranking: Options,
) -> Result<Report, CliError> {
    let full = edit::preview(file, loaded, batch, editing, PreviewScope::Inferred)?;
    let trials = Trials {
        file,
        loaded,
        batch,
        editing,
        full: &full,
    };
    let projects = full
        .after
        .iter()
        .filter_map(|after| {
            let before = project(&full.before, after.project.id)?;
            let stored = project(&loaded.schedules, after.project.id)?;
            Some(trials.attribution(before, after, stored, milestones, ranking))
        })
        .collect();
    Ok(Report {
        schema: SCHEMA,
        projects,
        unmatched_from: Vec::new(),
        unmatched_to: Vec::new(),
    })
}

fn project(schedules: &[Schedule], id: ProjectId) -> Option<&Schedule> {
    schedules.iter().find(|schedule| schedule.project.id == id)
}

struct Trials<'a> {
    file: &'a str,
    loaded: &'a Loaded,
    batch: (&'a [Edit], &'a [String]),
    editing: edit::Options<'a>,
    full: &'a Preview,
}

impl Trials<'_> {
    fn attribution(
        &self,
        before: &Schedule,
        after: &Schedule,
        stored: &Schedule,
        milestones: &[String],
        options: Options,
    ) -> ProjectAttribution {
        let mut finish = Measurement::new(
            calendar(before, before.project.default_calendar),
            (stored.project.stored.scheduled_finish, None),
            (
                before.project.stored.scheduled_finish,
                after.project.stored.scheduled_finish,
            ),
        );
        let mut tracked: Vec<_> = milestones
            .iter()
            .map(|code| {
                let earlier = before.activity_by_code(code);
                let later = after.activity_by_code(code);
                let basis = earlier.map_or_else(
                    || calendar(after, later.map(|activity| activity.calendar)),
                    |activity| calendar(before, Some(activity.calendar)),
                );
                (
                    code.clone(),
                    Measurement::new(
                        basis,
                        (stored.activity_by_code(code).and_then(stored_finish), None),
                        (
                            earlier.and_then(stored_finish),
                            later.and_then(stored_finish),
                        ),
                    ),
                )
            })
            .collect();
        let ranking = self.rank(after, before, &finish, &tracked, options);
        let edits = self.batch.0.len() + usize::from(self.editing.data_date.is_some());
        let step = Step {
            kind: Kind::Edits,
            edits,
            finish: finish.step(after.project.stored.scheduled_finish, edits),
            milestones: tracked
                .iter_mut()
                .map(|(code, measure)| Milestone {
                    code: code.clone(),
                    date: measure.step(held_date(after, code), edits),
                })
                .collect(),
            ranking: Some(ranking),
            changeset: None,
        };
        ProjectAttribution {
            code: after.project.short_name.clone(),
            finish: finish.finish(),
            milestones: tracked
                .into_iter()
                .map(|(code, measure)| Milestone::<Endpoint> {
                    code,
                    date: measure.finish(),
                })
                .collect(),
            steps: vec![step],
            not_carried: BTreeSet::new(),
        }
    }

    fn rank(
        &self,
        full: &Schedule,
        before: &Schedule,
        finish: &Measurement,
        milestones: &[(String, Measurement)],
        options: Options,
    ) -> Ranking {
        let edits: Vec<_> = self.batch.0.iter().enumerate().collect();
        let mut relationships = BTreeMap::new();
        for (index, link) in &self.full.links {
            if let Some(subject) = Subject::for_link(edits[*index].1, link) {
                relationships.entry(link.id).or_insert(subject);
            }
        }
        let subject = |index: usize, edit: &Edit| {
            self.full
                .links
                .get(&index)
                .and_then(|link| relationships.get(&link.id))
                .cloned()
                .or_else(|| Subject::for_edit(edit))
        };
        let affected = rank::subjects(&edits, true, subject);
        let own: BTreeMap<_, _> = rank::subjects(&edits, false, subject).into_iter().collect();
        let floats = full
            .activities
            .values()
            .filter_map(|activity| Some((activity.code.as_str(), activity.stored.total_float?)));
        let (selected, unmeasured) = rank::select(affected, options, floats);
        let prerequisites = prerequisites(self.batch.0, &self.full.links);
        let shown = selected
            .into_iter()
            .map(|(subject, mut withheld)| {
                // TF-044 items 12–13. Include a creator in an alone run and remove
                // the edits that need it when withholding that creator.
                let mut alone = own[&subject].clone();
                for (index, needs) in prerequisites.iter().enumerate().rev() {
                    if alone.contains(&index) {
                        alone.extend(needs);
                    }
                }
                for (index, needs) in prerequisites.iter().enumerate() {
                    if needs.iter().any(|needed| withheld.contains(needed)) {
                        withheld.insert(index);
                    }
                }
                let without = self.trial(
                    (0..edits.len()).filter(|index| !withheld.contains(index)),
                    before,
                );
                let after_alone = self.trial(alone, before);
                let difference = |from: &Schedule, to: &Schedule| {
                    effect(Some(from), Some(to), finish, milestones)
                };
                let (withheld, refusal) = match &without {
                    Ok(without) => (difference(without, full), None),
                    Err(error) => (
                        effect(None, None, finish, milestones),
                        Some(error.message.clone()),
                    ),
                };
                let alone = match &after_alone {
                    Ok(alone) => difference(before, alone),
                    Err(error) => {
                        let mut measurement = effect(None, None, finish, milestones);
                        measurement.refusal = Some(error.message.clone());
                        measurement
                    }
                };
                Withheld {
                    subject,
                    finish_hours: withheld.finish_hours,
                    milestones: withheld.milestones,
                    refusal,
                    alone: Some(alone),
                }
            })
            .collect();
        Ranking::new(shown, unmeasured, options)
    }

    fn trial(
        &self,
        indices: impl IntoIterator<Item = usize>,
        before: &Schedule,
    ) -> Result<Schedule, CliError> {
        let (edits, sources): (Vec<_>, Vec<_>) = indices
            .into_iter()
            .map(|index| {
                (
                    self.batch.0[index].clone(),
                    self.batch.1.get(index).cloned().unwrap_or_default(),
                )
            })
            .unzip();
        if edits.is_empty() && self.editing.data_date.is_none() {
            return Ok(before.clone());
        }
        let preview = edit::preview(
            self.file,
            self.loaded,
            (&edits, &sources),
            self.editing,
            PreviewScope::Fixed(self.full.scope),
        )?;
        Ok(preview
            .after
            .into_iter()
            .find(|s| s.project.id == before.project.id)
            .unwrap_or_else(|| before.clone()))
    }
}

/// An edit needs the latest earlier creator of each name it uses, and a WBS
/// node's delete needs the edits before it that could empty the node.
fn prerequisites(edits: &[Edit], links: &BTreeMap<usize, Relationship>) -> Vec<BTreeSet<usize>> {
    let mut creators: Vec<(usize, Vec<Name>)> = Vec::new();
    let mut link_creators = BTreeMap::new();
    edits
        .iter()
        .enumerate()
        .map(|(index, edit)| {
            let mut found: BTreeSet<_> = edit
                .needs()
                .iter()
                .filter(|name| !matches!(name, Name::Link(..)))
                .filter_map(|name| {
                    creators.iter().rev().find_map(|(at, made)| {
                        made.iter().any(|other| other.same(name)).then_some(*at)
                    })
                })
                .collect();
            // A node is deleted once it's empty, so it needs every earlier
            // edit that can take activities or nodes out of it.
            if matches!(edit, Edit::DeleteWbs { .. }) {
                found.extend(edits[..index].iter().enumerate().filter_map(|(at, e)| {
                    matches!(
                        e,
                        Edit::DeleteActivity { .. }
                            | Edit::SetWbs { .. }
                            | Edit::MoveWbs { .. }
                            | Edit::DeleteWbs { .. }
                    )
                    .then_some(at)
                }));
            }
            let creates = edit.creates();
            if !creates.is_empty() {
                creators.push((index, creates));
            }
            if let Some(link) = links.get(&index) {
                if matches!(edit, Edit::AddLink { .. }) {
                    link_creators.insert(link.id, index);
                } else {
                    found.extend(link_creators.get(&link.id));
                }
            }
            found
        })
        .collect()
}

fn held_date(schedule: &Schedule, code: &str) -> Option<totalfloat_model::DateTime> {
    schedule.activity_by_code(code).and_then(stored_finish)
}

fn effect(
    from: Option<&Schedule>,
    to: Option<&Schedule>,
    finish: &Measurement,
    milestones: &[(String, Measurement)],
) -> Alone {
    let scheduled = |schedule: &Schedule| schedule.project.stored.scheduled_finish;
    Alone {
        finish_hours: finish.movement(from.and_then(scheduled), to.and_then(scheduled)),
        milestones: milestones
            .iter()
            .map(|(code, measure)| MilestoneEffect {
                code: code.clone(),
                moved_hours: measure.movement(
                    from.and_then(|schedule| held_date(schedule, code)),
                    to.and_then(|schedule| held_date(schedule, code)),
                ),
            })
            .collect(),
        refusal: None,
    }
}
