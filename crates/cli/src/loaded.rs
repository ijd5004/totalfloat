//! A file and its mapped model, so a command or MCP handle maps it once.

use std::collections::BTreeMap;

use totalfloat_model::{ActivityId, ActivityType, Schedule};
use totalfloat_xer::{
    LostKind, LostRow, RawXer, lost_network_row_list,
    mapping::{DiagnosticKind, Diagnostics},
    to_model,
    typed::Decimal,
};

use crate::error::CliError;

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

    /// Warns on stderr about each lag read as the nearest minute (TF-012
    /// item 4, docs/rules/TF-012-xer-hours-and-whole-minutes.md), for the
    /// commands whose report has no place for it: `check`, `query` and
    /// `export`. Standard output, and so a JSON report, is unchanged.
    pub fn warn_rounded_lags(&self) {
        let (lines, total) = rounded_lags(&self.raw, &self.diagnostics);
        for line in &lines {
            eprintln!("warning: {line}");
        }
        if total > lines.len() {
            eprintln!(
                "warning: and {} more lags read as the nearest minute",
                total - lines.len()
            );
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
    let id = schedule.project.id.0;
    let rows = lost_network_row_list(raw, diagnostics);
    // A refusal names the rows behind it, so a file nobody can share can still
    // be fixed (TF-012, docs/rules/TF-012-xer-hours-and-whole-minutes.md). They
    // go in the message: callers that show only the message show them too,
    // and `problems` stays for the edits of a batch.
    let refuse = |message: String, lost: &[&LostRow]| {
        let listed = if lost.len() > LISTED {
            format!("; the first {LISTED} are listed")
        } else {
            String::new()
        };
        let lines = describe(raw, diagnostics, lost).join("\n  ");
        Err(CliError::new(
            "incomplete-network",
            format!("{message}{listed}:\n  {lines}"),
            "correct each row listed where the file was made and export the file again, or use other projects alone",
        ))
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
            &unowned,
        );
    }
    let lost: Vec<&LostRow> = rows.iter().filter(|r| r.projects.contains(&id)).collect();
    if !lost.is_empty() {
        let tasks = lost.iter().filter(|r| r.kind == LostKind::Task).count();
        return refuse(
            format!(
                "project {id} lost {tasks} tasks and {} relationships in mapping, so it isn't the network its stored results came from",
                lost.len() - tasks
            ),
            &lost,
        );
    }
    if lost_assignment((raw, diagnostics), schedule) {
        return Err(CliError::new(
            "incomplete-network",
            format!("project {id} lost an assignment on resource-dependent work"),
            "`inspect` reports rows left out of the model; other projects can be used alone",
        ));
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

/// One line for each of the first [`LISTED`] relationships whose lag was a
/// fraction of a minute, and how many there are: which row and relationship,
/// the lag as written and the minutes it's read as (TF-012 item 4,
/// docs/rules/TF-012-xer-hours-and-whole-minutes.md).
#[must_use]
pub fn rounded_lags(raw: &RawXer, diagnostics: &Diagnostics) -> (Vec<String>, usize) {
    if diagnostics.rounded_lags.is_empty() {
        return (Vec::new(), 0);
    }
    let codes = task_codes(raw);
    let lines = diagnostics
        .rounded_lags
        .iter()
        .take(LISTED)
        .map(|(row, minutes)| {
            let table = &raw.tables()[row.table];
            let cell = |field: &str| {
                table
                    .field_index(field)
                    .and_then(|column| table.rows[row.row].get(column))
            };
            format!(
                "{} row {}: {}: lag_hr_cnt is `{}` hours, which isn't a whole number of minutes, so it's read as {} minutes",
                table.name,
                row.row + 1,
                relationship(&codes, &cell),
                cell("lag_hr_cnt").unwrap_or_default(),
                minutes.get(),
            )
        })
        .collect();
    (lines, diagnostics.rounded_lags.len())
}

/// An activity by its ID, from its `task_id` cell.
fn activity(codes: &BTreeMap<&str, &str>, task: Option<&str>) -> String {
    match task {
        Some(task) => codes
            .get(task)
            .map_or_else(|| format!("task_id {task}"), |code| (*code).to_owned()),
        None => "an activity with no task_id".to_owned(),
    }
}

/// A `TASKPRED` row as its relationship ID and its two activities' IDs.
fn relationship<'a>(
    codes: &BTreeMap<&str, &str>,
    cell: &impl Fn(&str) -> Option<&'a str>,
) -> String {
    let id = |field: &str| cell(field).filter(|c| !c.is_empty());
    format!(
        "relationship {} from {} to {}",
        id("task_pred_id").unwrap_or("with no task_pred_id"),
        activity(codes, id("pred_task_id")),
        activity(codes, id("task_id")),
    )
}

/// One line for each of the first [`LISTED`] lost rows: which row, what it
/// was, and the field and value that kept it out.
fn describe(raw: &RawXer, diagnostics: &Diagnostics, lost: &[&LostRow]) -> Vec<String> {
    let codes = task_codes(raw);
    lost.iter()
        .take(LISTED)
        .map(|lost| {
            let table = &raw.tables()[lost.row.table];
            let cell = |field: &str| {
                table
                    .field_index(field)
                    .and_then(|column| table.rows[lost.row.row].get(column))
            };
            let id = |field: &str| cell(field).filter(|c| !c.is_empty());
            let what = match lost.kind {
                LostKind::Task => format!("activity {}", activity(&codes, id("task_id"))),
                LostKind::Relationship => relationship(&codes, &cell),
            };
            let why = match diagnostics.omissions.get(&lost.row) {
                Some(d) if d.kind == DiagnosticKind::SkippedRow => reason(&d.field, cell(&d.field)),
                Some(d) => d.message.clone(),
                None => "it can't be read".to_owned(),
            };
            format!(
                "{} row {}: {what} was left out: {why}",
                table.name,
                lost.row.row + 1
            )
        })
        .collect()
}

/// Why a required value kept its row out, quoting the value as the file has
/// it. Hours must be whole minutes (TF-012), and a duration zero or more.
fn reason(field: &str, value: Option<&str>) -> String {
    let Some(value) = value else {
        return format!("it has no {field} value");
    };
    if value.is_empty() {
        return format!("{field} is empty");
    }
    let shown: String = value.chars().take(40).collect();
    let shown = if shown.len() < value.len() {
        format!("{shown}…")
    } else {
        shown
    };
    if !field.ends_with("_hr_cnt") {
        return format!("{field} is `{shown}`, which can't be read");
    }
    match value.parse::<Decimal>() {
        Ok(hours) if hours.coefficient() < 0 && field != "lag_hr_cnt" => {
            format!("{field} is `{shown}` hours, which is negative")
        }
        Ok(hours) if hours.is_whole_minutes() => {
            format!("{field} is `{shown}` hours, which is too large")
        }
        // A lag is read to the nearest minute (TF-012 item 4), so one that
        // isn't read is too large or too precise for that.
        Ok(hours) if field == "lag_hr_cnt" => {
            if hours.significant_places() <= 38 {
                format!("{field} is `{shown}` hours, which is too large")
            } else {
                format!("{field} is `{shown}` hours, which has more than 38 decimal places")
            }
        }
        Ok(_) => format!("{field} is `{shown}` hours, which isn't a whole number of minutes"),
        Err(_) => format!("{field} is `{shown}`, which isn't a number of hours"),
    }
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
            // Mapping keeps the first row of a repeated task_id.
            if let (Some(task), Some(code)) = (row.get(task), row.get(code))
                && !code.is_empty()
            {
                codes.entry(task).or_insert(code);
            }
        }
    }
    codes
}

#[cfg(test)]
mod tests {
    use super::reason;

    /// A lag is read to the nearest minute (TF-012 item 4), so the reason one
    /// wasn't read names the limit it passed.
    #[test]
    fn a_lag_that_isn_t_read_says_why() {
        let too_precise = format!("0.{}1", "0".repeat(38));
        assert_eq!(
            reason("lag_hr_cnt", Some(&too_precise)),
            format!(
                "lag_hr_cnt is `0.{}…` hours, which has more than 38 decimal places",
                "0".repeat(38)
            )
        );
        assert_eq!(
            reason("lag_hr_cnt", Some("99999999999999999999.004")),
            "lag_hr_cnt is `99999999999999999999.004` hours, which is too large"
        );
        assert_eq!(
            reason("target_drtn_hr_cnt", Some("0.01")),
            "target_drtn_hr_cnt is `0.01` hours, which isn't a whole number of minutes"
        );
        assert_eq!(
            reason("lag_hr_cnt", Some("8h")),
            "lag_hr_cnt is `8h`, which isn't a number of hours"
        );
    }
}
