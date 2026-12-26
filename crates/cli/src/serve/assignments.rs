//! `GET /api/1/assignments`: one activity's resource and role assignments,
//! each with its units, for the inspector's Resources section.

use std::sync::Arc;

use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::response::Response;
use serde::Serialize;
use totalfloat_model as m;

use super::{App, Params, json, on_view};
use crate::error::CliError;

/// `totalfloat.assignments/1`: an activity's assignments.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct Assignments {
    #[schemars(extend("const" = "totalfloat.assignments/1"))]
    schema: &'static str,
    /// The activity. XER: `TASK.task_id`.
    activity: u64,
    /// Its assignments, by resource, then role, then ID; those with no
    /// resource last.
    assignments: Vec<Assignment>,
}

/// One assignment: a resource, a role, or a resource filling a role.
#[derive(Debug, Serialize, schemars::JsonSchema)]
struct Assignment {
    /// XER: `TASKRSRC.taskrsrc_id`.
    id: u64,
    /// The resource's short name, or null for a role with no resource.
    /// XER: `RSRC.rsrc_short_name` of `TASKRSRC.rsrc_id`.
    resource: Option<String>,
    /// The role's short name: the role the resource fills, or the role
    /// wanted when there's no resource; null for none. XER:
    /// `ROLES.role_short_name` of `TASKRSRC.role_id`.
    role: Option<String>,
    /// XER: `TASKRSRC.target_qty`.
    budgeted_units: Option<f64>,
    /// XER: `TASKRSRC.remain_qty`.
    remaining_units: Option<f64>,
}

/// The assignments of the activity whose `task_id` is `id`, or `None` if no
/// schedule holds it.
#[must_use]
pub fn of(schedules: &[m::Schedule], id: u64) -> Option<Assignments> {
    let activity = m::ActivityId(id);
    let s = schedules
        .iter()
        .find(|s| s.activities.contains_key(&activity))?;
    let mut assignments: Vec<Assignment> = s
        .assignments
        .values()
        .filter(|a| a.activity == activity)
        .map(|a| Assignment {
            id: a.id.0,
            resource: a
                .resource
                .and_then(|r| s.resources.get(&r))
                .map(|r| r.short_name.clone()),
            role: a
                .role
                .and_then(|r| s.roles.get(&r))
                .map(|r| r.short_name.clone()),
            budgeted_units: a.amounts.budgeted_units,
            remaining_units: a.amounts.remaining_units,
        })
        .collect();
    assignments.sort_by(|a, b| {
        (a.resource.is_none(), &a.resource, &a.role, a.id).cmp(&(
            b.resource.is_none(),
            &b.resource,
            &b.role,
            b.id,
        ))
    });
    Some(Assignments {
        schema: "totalfloat.assignments/1",
        activity: id,
        assignments,
    })
}

/// `GET /api/1/assignments?id=TASK_ID`.
pub(super) async fn get(
    State(app): State<Arc<App>>,
    params: Result<Query<Params>, QueryRejection>,
) -> Response {
    on_view(app, params, &["id"], |view, params| {
        let Some(text) = params.get("id") else {
            return Err(CliError::new(
                "missing-argument",
                "assignments needs an activity",
                "add ?id=TASK_ID, with the activity's task_id",
            ));
        };
        let id = text.parse().map_err(|_| {
            CliError::new(
                "bad-id",
                format!("{text} isn't an activity's task_id"),
                "give the whole number in `query --columns id`",
            )
        })?;
        let found = of(&view.loaded.schedules, id).ok_or_else(|| {
            CliError::new(
                "no-such-activity",
                format!("no activity has task_id {id}"),
                "`query --columns id,code` lists activities with their task_id",
            )
        })?;
        Ok(json(&found))
    })
    .await
}
