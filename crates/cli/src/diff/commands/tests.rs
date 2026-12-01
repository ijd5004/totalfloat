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
    ) {
        let mut start = fixture();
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

#[test]
fn reports_a_calendar_exception_by_its_calendar_name() {
    let before = fixture();
    let mut after = before.clone();
    let calendar = after.calendars.values_mut().next().unwrap();
    calendar
        .exceptions
        .insert("2026-02-10".parse().unwrap(), vec![]);
    let name = calendar.name.clone();
    let report = between(&before, &after);
    assert_eq!(report.commands.edits, []);
    assert_eq!(
        report
            .not_carried
            .into_iter()
            .map(|item| (item.kind, item.name))
            .collect::<Vec<_>>(),
        [("calendar", name)]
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
