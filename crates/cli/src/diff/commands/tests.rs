use super::*;
use proptest::prelude::*;
use serde_json::json;

fn fixture() -> Schedule {
    let bytes = include_bytes!("../../../../../fixtures/xer/batches/001/rel-fs-positive.xer");
    let raw = totalfloat_xer::read(bytes.to_vec()).unwrap();
    Loaded::new(raw).schedules.remove(0)
}

proptest! {
    #[test]
    fn generated_batches_round_trip(
        original in 60i64..1200,
        remaining in 10i64..60,
        percent in 1u32..99,
        lag in -60i64..120,
        milestone in any::<bool>(),
        delete in any::<bool>(),
        holiday in 13u32..24,
        hours_per_day in 1u32..=24,
        saturday in any::<bool>(),
        remove_exception in any::<bool>(),
        night in any::<bool>(),
    ) {
        let mut start = fixture();
        let weekdays = start.calendars.get_mut(&CalendarId(100)).unwrap();
        weekdays.exceptions.insert("2026-01-12".parse().unwrap(), vec![]);
        if milestone {
            for calendar in start.calendars.values_mut() {
                "Shared name".clone_into(&mut calendar.name);
            }
            start.activities.get_mut(&ActivityId(2)).unwrap().activity_type = ActivityType::ResourceDependent;
        }
        let mut target = Replay::new(&start);
        let date = "2026-01-13 08:00";
        target.schedule.project.data_date = date.parse().ok();
        let span = |m| Span::hours_of(Minutes::new(m)).unwrap();
        let mut edits = vec![
            json!({"op":"add_wbs","code":"CIV","name":"Civil","parent":"rel-fs-positive"}),
            json!({"op":"add_wbs","code":"PAD","name":"Pads","parent":"CIV"}),
            json!({"op":"add_activity","code":"A3","name":"Place concrete","wbs":"PAD","duration":span(original)}),
            json!({"op":"set_name","activity":"A1","name":"Set out"}),
            json!({"op":"set_wbs","activity":"A1","wbs":"CIV"}),
            json!({"op":"set_constraint","activity":"A3","constraint":"start-on-or-after","date":date}),
            json!({"op":"set_constraint","activity":"A3","constraint":"finish-on-or-before","date":"2026-01-30 17:00","secondary":true}),
            json!({"op":"set_expected_finish","activity":"A3","date":"2026-01-27 17:00"}),
            json!({"op":"set_progress","activity":"A3","actual_start":"2026-01-12 08:00","remaining":span(remaining),"percent":percent}),
            json!({"op":"set_suspend","activity":"A3","suspend":"2026-01-12 17:00","resume":date}),
            json!({"op":"add_code_type","name":"Phase","max_length":12}),
            json!({"op":"add_code_value","code_type":"Phase","value":"CIV"}),
            json!({"op":"set_code","activity":"A3","code_type":"Phase","value":"CIV"}),
            json!({"op":"change_link","predecessor":"A1","successor":"A2","lag":span(lag)}),
            json!({"op":"add_link","predecessor":"A1","successor":"A3"}),
        ];
        edits.push(json!({"op":"add_calendar_exception","calendar":"100","date":format!("2026-01-{holiday}"),"shifts":["09:00-12:00"]}));
        edits.push(json!({"op":"set_hours_per_day","calendar":"100","hours":hours_per_day}));
        if saturday {
            edits.push(json!({"op":"set_work_week","calendar":"100","day":"saturday","shifts":["08:00-12:00"]}));
            edits.push(json!({"op":"set_work_week","calendar":"100","day":"friday"}));
        }
        if remove_exception {
            edits.push(json!({"op":"remove_calendar_exception","calendar":"100","date":"2026-01-12"}));
        }
        if night {
            edits.push(json!({"op":"add_calendar","name":"Night","copy_of":"200"}));
            edits.push(json!({"op":"set_work_week","calendar":"Night","day":"sunday"}));
            edits.push(json!({"op":"set_calendar","activity":"A3","calendar":"Night"}));
        }
        if milestone {
            edits.push(json!({"op":"set_type","activity":"A2","activity_type":"finish-milestone"}));
            edits.push(json!({"op":"set_calendar","activity":"A2","calendar":"100"}));
        }
        if delete {
            edits.push(json!({"op":"delete_activity","activity":"A2"}));
        }
        for edit in edits {
            let edit = serde_json::from_value(edit).unwrap();
            apply(&mut target.schedule, &edit, &mut target.ids).unwrap();
        }
        let report = between(&start, &target.schedule);
        prop_assert!(report.not_carried.is_empty(), "{:?}", report.not_carried);
        prop_assert_eq!(report.commands.options.data_date.as_deref(), Some(date));
        let mut replayed = start.clone();
        replayed.project.data_date = date.parse().ok();
        let mut ids = Replay::new(&start).ids;
        for edit in &report.commands.edits {
            apply(&mut replayed, edit, &mut ids).unwrap();
        }
        prop_assert_eq!(replayed, target.schedule);
    }
}

/// The fixture with its weekday calendar as the project's.
fn on_project_calendar() -> Schedule {
    let mut start = fixture();
    start.project.default_calendar = Some(CalendarId(100));
    start
}

/// Apply `source` to `start` for the later schedule, export the edits between
/// the two, replay them on `start`, and check both schedule to the same dates.
fn replay_matches(start: &Schedule, source: &[serde_json::Value], moves: bool) -> Vec<Edit> {
    let mut later = Replay::new(start);
    for edit in source {
        let edit = serde_json::from_value(edit.clone()).unwrap();
        apply(&mut later.schedule, &edit, &mut later.ids).unwrap();
    }
    let later = later.schedule;
    let report = between(start, &later);
    assert!(report.not_carried.is_empty(), "{:?}", report.not_carried);
    let mut replayed = start.clone();
    let mut ids = Replay::new(start).ids;
    for edit in &report.commands.edits {
        apply(&mut replayed, edit, &mut ids).unwrap();
    }
    assert_eq!(replayed, later);
    let dates = |schedule: &Schedule| {
        let result = totalfloat_engine::schedule(schedule, &schedule.project.options).unwrap();
        result
            .activities
            .iter()
            .map(|(id, a)| {
                let v = &a.values;
                let code = schedule.activity(*id).unwrap().code.clone();
                (
                    code,
                    [v.early_start, v.early_finish, v.late_start, v.late_finish],
                )
            })
            .collect::<BTreeMap<_, _>>()
    };
    assert_eq!(dates(&replayed), dates(&later));
    assert_eq!(
        dates(start) != dates(&later),
        moves,
        "whether the change moves dates"
    );
    report.commands.edits
}

#[test]
fn an_added_exception_replays_to_the_same_dates() {
    let edits = replay_matches(
        &on_project_calendar(),
        &[
            json!({"op":"add_calendar_exception","calendar":"Synthetic weekdays","date":"2026-01-12"}),
        ],
        true,
    );
    assert_eq!(
        serde_json::to_value(edits).unwrap(),
        json!([{"op":"add_calendar_exception","calendar":"Synthetic weekdays","date":"2026-01-12","shifts":[]}])
    );
}

#[test]
fn a_work_week_replays_to_the_same_dates() {
    let edits = replay_matches(
        &on_project_calendar(),
        &[
            json!({"op":"set_work_week","calendar":"Synthetic weekdays","day":"monday"}),
            json!({"op":"set_work_week","calendar":"Synthetic weekdays","day":"saturday","shifts":["07:00-15:00"]}),
        ],
        true,
    );
    // Saturday gains work before Monday loses it.
    let days: Vec<_> = edits
        .iter()
        .map(|edit| serde_json::to_value(edit).unwrap()["day"].clone())
        .collect();
    assert_eq!(days, [json!("saturday"), json!("monday")]);
}

#[test]
fn hours_per_day_replay_to_the_same_dates() {
    // Durations are held in hours, so hours per day change no dates (TF-033).
    let edits = replay_matches(
        &on_project_calendar(),
        &[
            json!({"op":"set_hours_per_day","calendar":"Synthetic weekdays","hours":10}),
            json!({"op":"set_hours_per_period","calendar":"Synthetic weekdays","period":"week","hours":50}),
        ],
        false,
    );
    assert_eq!(
        serde_json::to_value(edits).unwrap(),
        json!([
            {"op":"set_hours_per_day","calendar":"Synthetic weekdays","hours":10.0},
            {"op":"set_hours_per_period","calendar":"Synthetic weekdays","period":"week","hours":50.0},
        ])
    );
}

#[test]
fn a_new_calendar_comes_before_the_activity_that_uses_it() {
    let edits = replay_matches(
        &fixture(),
        &[
            json!({"op":"add_calendar","name":"Night shift","copy_of":"Synthetic weekdays"}),
            json!({"op":"set_work_week","calendar":"Night shift","day":"monday","shifts":["20:00-24:00"]}),
            json!({"op":"add_calendar_exception","calendar":"Night shift","date":"2026-01-13"}),
            json!({"op":"add_activity","code":"A3","name":"Night pour","wbs":"rel-fs-positive","calendar":"Night shift","duration":"8h"}),
            json!({"op":"add_link","predecessor":"A1","successor":"A3"}),
        ],
        true,
    );
    let ops: Vec<_> = edits
        .iter()
        .map(|edit| {
            serde_json::to_value(edit).unwrap()["op"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    let add = ops.iter().position(|op| op == "add_calendar").unwrap();
    let activity = ops.iter().position(|op| op == "add_activity").unwrap();
    assert!(add < activity, "{ops:?}");
}

#[test]
fn names_a_calendar_only_in_the_earlier_schedule() {
    let before = fixture();
    let mut after = before.clone();
    after
        .calendars
        .retain(|_, c| c.name != "Synthetic seven-day sixteen-hour");
    for a in after.activities.values_mut() {
        a.calendar = CalendarId(100);
    }
    let report = between(&before, &after);
    let calendars: Vec<_> = report
        .not_carried
        .iter()
        .filter(|item| item.kind == "calendar")
        .map(|item| (item.name.as_str(), item.reason.as_str()))
        .collect();
    assert_eq!(
        calendars,
        [(
            "Synthetic seven-day sixteen-hour",
            "the calendar is only in the earlier schedule"
        )]
    );
}

#[test]
fn warns_about_assignment_side_effects_and_curve_changes() {
    let bytes = include_bytes!("../../../../../fixtures/xer/curves.xer").to_vec();
    let before = Loaded::new(totalfloat_xer::read(bytes).unwrap())
        .schedules
        .remove(0);
    let mut after = before.clone();
    after
        .activities
        .values_mut()
        .find(|a| a.code == "A1")
        .unwrap()
        .remaining_duration = Minutes::new(480);
    after.resource_curves.values_mut().next().unwrap().points[0] = 42.0;
    let report = between(&before, &after);
    assert!(
        report
            .not_carried
            .iter()
            .any(|warning| warning.kind == "assignment")
    );
    assert!(
        report
            .not_carried
            .iter()
            .any(|warning| warning.kind == "resource_curve")
    );
}

#[test]
fn published_schemas_cover_both_documents() {
    let data = fixture();
    let report = serde_json::to_value(between(&data, &data)).unwrap();
    let schema: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../docs/schemas/diff-commands-1.schema.json"
    ))
    .unwrap();
    assert_eq!(report["schema"], schema["$id"]);
    let keys = |object: &serde_json::Value| {
        object
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(keys(&report), keys(&schema["properties"]));
    assert_eq!(
        schema["properties"]["commands"]["$ref"],
        "command-1.schema.json"
    );
    let published: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../docs/schemas/command-1.schema.json"
    ))
    .unwrap();
    let mut generated = serde_json::to_value(schemars::schema_for!(Commands)).unwrap();
    generated["$id"] = json!("totalfloat.command/1");
    generated["title"] = json!("totalfloat.command/1");
    assert_eq!(generated, published);
}

#[test]
fn names_calendars_in_a_base_chain_without_edits() {
    // A resource calendar built on the weekdays holds a copy of its holidays.
    let mut before = fixture();
    let mut built = before.calendars[&CalendarId(100)].clone();
    built.id = CalendarId(300);
    "Crew".clone_into(&mut built.name);
    built.kind = CalendarType::Resource;
    built.base = Some(CalendarId(100));
    before.calendars.insert(built.id, built);
    let holiday: totalfloat_model::Date = "2026-01-12".parse().unwrap();
    let mut after = before.clone();
    for id in [100, 300] {
        let calendar = after.calendars.get_mut(&CalendarId(id)).unwrap();
        calendar.exceptions.insert(holiday, vec![]);
    }
    let report = between(&before, &after);
    assert_eq!(report.commands.edits, []);
    let calendars: Vec<_> = report
        .not_carried
        .iter()
        .filter(|item| item.kind == "calendar")
        .map(|item| (item.name.as_str(), item.reason.as_str()))
        .collect();
    let reason = "the calendar is built on another or is the base of one";
    assert_eq!(
        calendars,
        [("Crew", reason), ("Synthetic weekdays", reason)]
    );
}

#[test]
fn two_later_calendars_with_one_name_do_not_share_an_earlier_one() {
    let before = fixture();
    let mut after = before.clone();
    let mut copy = after.calendars[&CalendarId(100)].clone();
    copy.id = CalendarId(400);
    copy.exceptions
        .insert("2026-01-12".parse().unwrap(), vec![]);
    after.calendars.insert(copy.id, copy);
    let report = between(&before, &after);
    assert_eq!(report.commands.edits, []);
    assert!(
        report
            .not_carried
            .iter()
            .any(|item| item.kind == "calendar" && item.name == "Synthetic weekdays"),
        "{:?}",
        report.not_carried
    );
}

#[test]
fn names_dictionary_rows_no_edit_carries() {
    let before = fixture();
    let mut later = Replay::new(&before);
    for edit in [
        json!({"op":"add_obs","obs":"Owner"}),
        json!({"op":"add_project_code_type","name":"Region"}),
        json!({"op":"add_project_code_value","code_type":"Region","value":"WEST","description":"West"}),
    ] {
        let edit = serde_json::from_value(edit).unwrap();
        apply(&mut later.schedule, &edit, &mut later.ids).unwrap();
    }
    let mut after = later.schedule;
    after.cost_accounts.insert(
        totalfloat_model::CostAccountId(900),
        totalfloat_model::CostAccount {
            id: totalfloat_model::CostAccountId(900),
            short_name: "SITE".to_owned(),
            name: "Site costs".to_owned(),
            parent: None,
            sequence: None,
            description: String::new(),
            source: None,
        },
    );
    after.expense_categories.insert(
        totalfloat_model::ExpenseCategoryId(900),
        totalfloat_model::ExpenseCategory {
            id: totalfloat_model::ExpenseCategoryId(900),
            name: "Fees".to_owned(),
            sequence: None,
            source: None,
        },
    );
    after.notebook_topics.insert(
        totalfloat_model::NotebookTopicId(900),
        totalfloat_model::NotebookTopic {
            id: totalfloat_model::NotebookTopicId(900),
            name: "Risks".to_owned(),
            sequence: 1,
            for_eps: false,
            for_projects: false,
            for_wbs: false,
            for_activities: true,
            source: None,
        },
    );
    let report = between(&before, &after);
    assert_eq!(report.commands.edits, []);
    let named: Vec<_> = report
        .not_carried
        .iter()
        .map(|item| (item.kind, item.name.as_str(), item.reason.as_str()))
        .collect();
    let reason = "outside the scope of command export";
    for expected in [
        ("obs", "Owner"),
        ("project_code_type", "Region"),
        ("project_code_value", "Region=WEST"),
        ("cost_account", "SITE"),
        ("expense_category", "Fees"),
        ("notebook_topic", "Risks"),
    ] {
        assert!(
            named.contains(&(expected.0, expected.1, reason)),
            "{expected:?} in {named:?}"
        );
    }
    assert_eq!(named.len(), 6, "{named:?}");
}

#[test]
fn a_removed_dictionary_row_is_named_too() {
    let mut before = fixture();
    before.obs.insert(
        totalfloat_model::ObsId(900),
        totalfloat_model::Obs {
            id: totalfloat_model::ObsId(900),
            parent: None,
            name: "Contractor".to_owned(),
            description: String::new(),
            sequence: 1,
            source: None,
        },
    );
    let mut after = before.clone();
    after.obs.remove(&totalfloat_model::ObsId(900));
    let report = between(&before, &after);
    assert_eq!(report.commands.edits, []);
    assert!(
        report
            .not_carried
            .iter()
            .any(|item| item.kind == "obs" && item.name == "Contractor"),
        "{:?}",
        report.not_carried
    );
}

#[test]
fn rows_that_share_a_name_are_named_apart() {
    let mut before = fixture();
    for (id, for_activities) in [(900, true), (901, false)] {
        before.notebook_topics.insert(
            totalfloat_model::NotebookTopicId(id),
            totalfloat_model::NotebookTopic {
                id: totalfloat_model::NotebookTopicId(id),
                name: "Scope".to_owned(),
                sequence: 1,
                for_eps: false,
                for_projects: false,
                for_wbs: !for_activities,
                for_activities,
                source: None,
            },
        );
    }
    let mut after = before.clone();
    for id in [900, 901] {
        let topic = after
            .notebook_topics
            .get_mut(&totalfloat_model::NotebookTopicId(id))
            .unwrap();
        topic.sequence = 2;
    }
    let report = between(&before, &after);
    let topics: Vec<_> = report
        .not_carried
        .iter()
        .filter(|item| item.kind == "notebook_topic")
        .map(|item| item.name.as_str())
        .collect();
    assert_eq!(topics, ["Scope (900)", "Scope (901)"]);
}
