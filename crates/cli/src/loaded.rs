//! A file and its mapped model, so a command or MCP handle maps it once.

use std::collections::BTreeMap;

use totalfloat_model::{ActivityId, ActivityType, Schedule};
use totalfloat_xer::{
    LostKind, LostRow, RawXer, lost_network_row_list, lost_network_rows,
    mapping::{DiagnosticKind, Diagnostics},
    to_model,
    typed::Decimal,
};

use crate::error::{CliError, Problem};

/// The most rows an `incomplete-network` refusal names.
const LISTED: usize = 20;

/// An XER file, read and mapped.
#[derive(Debug)]
pub struct Loaded {
    /// The file as read, which writing starts from.
    pub raw: RawXer,
    /// One schedule per project.
    pub schedules: Vec<Schedule>,
    /// What mapping found.
    pub diagnostics: Diagnostics,
}

impl Loaded {
    /// Maps a file that's been read.
    #[must_use]
    pub fn new(raw: RawXer) -> Self {
        let (schedules, diagnostics) = to_model(&raw);
        Self {
            raw,
            schedules,
            diagnostics,
        }
    }

    /// Refuses a project that isn't the network its stored results came from: it lost tasks or
    /// relationships in mapping, or an assignment that sets a calendar, or the
    /// file has network rows that can't be traced to any project.
    ///
    /// # Errors
    ///
    /// `incomplete-network`, saying what was lost.
    pub fn refuse_incomplete(&self, schedule: &Schedule) -> Result<(), CliError> {
        refuse_incomplete((&self.raw, &self.diagnostics), schedule)
    }
}

/// [`Loaded::refuse_incomplete`] for a file and what mapping it found, held
/// apart from its schedules.
///
/// # Errors
///
/// `incomplete-network`, saying what was lost.
pub fn refuse_incomplete(
    (raw, diagnostics): (&RawXer, &Diagnostics),
    schedule: &Schedule,
) -> Result<(), CliError> {
    let hint = "each row listed was left out of the model; correct it where the file was made and export the file again, or use other projects alone";
    let id = schedule.project.id.0;
    let rows = lost_network_row_list(raw, diagnostics);
    // A refusal names the rows behind it, so a file nobody can share can still
    // be fixed (TF-012, docs/rules/TF-012-xer-hours-and-whole-minutes.md).
    let refuse = |message: String, lost: Vec<&LostRow>| {
        let listed = if lost.len() > LISTED {
            format!("; the first {LISTED} are listed")
        } else {
            String::new()
        };
        let mut error = CliError::new("incomplete-network", format!("{message}{listed}"), hint);
        error.problems = describe(raw, diagnostics, &lost);
        Err(error)
    };
    // A row whose own project cell can't be read may belong to any project.
    let unowned: Vec<&LostRow> = rows
        .iter()
        .filter(|r| {
            let table = &raw.tables()[r.row.table];
            table
                .field_index("proj_id")
                .and_then(|column| table.rows[r.row.row].get(column))
                .and_then(|cell| cell.parse::<u64>().ok())
                .is_none()
        })
        .collect();
    if !unowned.is_empty() {
        return refuse(
            format!(
                "{} tasks or relationships belong to no known project",
                unowned.len()
            ),
            unowned,
        );
    }
    if let Some(counts) = lost_network_rows(raw, diagnostics).get(&id) {
        return refuse(
            format!(
                "project {id} lost {} tasks and {} relationships in mapping, so it isn't the network its stored results came from",
                counts.tasks, counts.relationships
            ),
            rows.iter().filter(|r| r.projects.contains(&id)).collect(),
        );
    }
    if lost_assignment((raw, diagnostics), schedule) {
        return refuse(
            format!("project {id} lost an assignment on resource-dependent work"),
            Vec::new(),
        );
    }
    Ok(())
}

/// An omitted assignment on resource-dependent work: its calendar comes from
/// that row, so the project's dates would be calculated on the wrong one.
fn lost_assignment((raw, diagnostics): (&RawXer, &Diagnostics), schedule: &Schedule) -> bool {
    diagnostics.omitted.iter().any(|row| {
        let table = &raw.tables()[row.table];
        let task = table.field_index("task_id");
        table.name == "TASKRSRC"
            && task
                .and_then(|column| table.rows[row.row].get(column))
                .and_then(|cell| cell.parse().ok())
                .and_then(|id| schedule.activities.get(&ActivityId(id)))
                .is_some_and(|a| a.activity_type == ActivityType::ResourceDependent)
    })
}

/// One problem for each of the first [`LISTED`] lost rows: which row, what
/// it was, and the field and value that kept it out.
fn describe(raw: &RawXer, diagnostics: &Diagnostics, lost: &[&LostRow]) -> Vec<Problem> {
    let codes = task_codes(raw);
    let activity = |task: Option<&str>| match task {
        Some(task) => codes
            .get(task)
            .map_or_else(|| format!("task_id {task}"), |code| (*code).to_owned()),
        None => "an unknown activity".to_owned(),
    };
    lost.iter()
        .take(LISTED)
        .map(|lost| {
            let table = &raw.tables()[lost.row.table];
            let cell = |field: &str| {
                table
                    .field_index(field)
                    .and_then(|column| table.rows[lost.row.row].get(column))
            };
            let what = match lost.kind {
                LostKind::Task => format!("activity {}", activity(cell("task_id"))),
                LostKind::Relationship => format!(
                    "relationship {} from {} to {}",
                    cell("task_pred_id").unwrap_or("with no task_pred_id"),
                    activity(cell("pred_task_id")),
                    activity(cell("task_id")),
                ),
            };
            let finding = diagnostics.details.iter().find(|d| {
                d.source == Some(lost.row)
                    && matches!(
                        d.kind,
                        DiagnosticKind::SkippedRow
                            | DiagnosticKind::OrphanRow
                            | DiagnosticKind::DuplicateId
                    )
            });
            let (why, hint) = match finding {
                Some(d) if d.kind == DiagnosticKind::SkippedRow => {
                    reason(&d.field, cell(&d.field).unwrap_or(""))
                }
                Some(d) => (d.message.clone(), FIX.to_owned()),
                None => ("it can't be read".to_owned(), FIX.to_owned()),
            };
            Problem {
                edit: None,
                source: format!("{} row {}", table.name, lost.row.row + 1),
                code: "row-left-out",
                message: format!("{what} was left out: {why}"),
                hint,
                depends_on: None,
                line: None,
                column: None,
            }
        })
        .collect()
}

const FIX: &str = "correct the row where the file was made and export it again";

/// Why a required value kept its row out, quoting the value as the file has
/// it, and what to do. Hours must be whole minutes (TF-012).
fn reason(field: &str, value: &str) -> (String, String) {
    let shown: String = value.chars().take(40).collect();
    let shown = if shown.len() < value.len() {
        format!("{shown}…")
    } else {
        shown
    };
    if value.is_empty() {
        return (format!("{field} is empty"), FIX.to_owned());
    }
    if !field.ends_with("_hr_cnt") {
        return (
            format!("{field} is `{shown}`, which can't be read"),
            FIX.to_owned(),
        );
    }
    let why = match value.parse::<Decimal>() {
        Ok(hours) if hours.is_whole_minutes() => {
            format!("{field} is `{shown}` hours, which is too large")
        }
        Ok(_) => format!("{field} is `{shown}` hours, which isn't a whole number of minutes"),
        Err(_) => format!("{field} is `{shown}`, which isn't a number of hours"),
    };
    (
        why,
        "TotalFloat reads hours that are a whole number of minutes; correct the value where the file was made and export it again".to_owned(),
    )
}

/// Each `TASK` row's activity ID (`task_code`), by its `task_id` cell.
fn task_codes(raw: &RawXer) -> BTreeMap<&str, &str> {
    let mut codes = BTreeMap::new();
    for table in raw.tables().iter().filter(|t| t.name == "TASK") {
        let (Some(task), Some(code)) =
            (table.field_index("task_id"), table.field_index("task_code"))
        else {
            continue;
        };
        for row in &table.rows {
            if let (Some(task), Some(code)) = (row.get(task), row.get(code)) {
                if !code.is_empty() {
                    codes.insert(task, code);
                }
            }
        }
    }
    codes
}
