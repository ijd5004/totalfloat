use super::*;
use proptest::prelude::*;
use serde_json::json;
use totalfloat_edit::ConstraintKind;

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
        let start = fixture();
        let mut target = Replay::new(&start);
        let date = "2026-01-13 08:00";
        target.schedule.project.data_date = date.parse().ok();
        let text = |s: &str| s.to_owned();
        let span = |m| Span::hours_of(Minutes::new(m));
        let mut edits = vec![
            Edit::AddWbs { code: text("CIV"), name: text("Civil"), parent: text("rel-fs-positive") },
            Edit::AddWbs { code: text("PAD"), name: text("Pads"), parent: text("CIV") },
            Edit::AddActivity {
                code: text("A3"), name: text("Place concrete"), wbs: text("PAD"),
                activity_type: None, calendar: None, duration: span(original),
            },
            Edit::SetName { activity: text("A1"), name: text("Set out") },
            Edit::SetWbs { activity: text("A1"), wbs: text("CIV") },
            Edit::SetConstraint {
                activity: text("A3"), constraint: ConstraintKind::StartOnOrAfter,
                date: Some(text(date)), secondary: false,
            },
            Edit::SetConstraint {
                activity: text("A3"), constraint: ConstraintKind::FinishOnOrBefore,
                date: Some(text("2026-01-30 17:00")), secondary: true,
            },
            Edit::SetExpectedFinish { activity: text("A3"), date: Some(text("2026-01-27 17:00")) },
            Edit::SetProgress {
                activity: text("A3"), actual_start: Some(text("2026-01-12 08:00")),
                actual_finish: None, remaining: span(remaining), percent: Some(f64::from(percent)),
            },
            Edit::SetSuspend {
                activity: text("A3"), suspend: text("2026-01-12 17:00"), resume: text(date),
            },
            Edit::AddCodeType { name: text("Phase"), scope: None, max_length: Some(12) },
            Edit::AddCodeValue { code_type: text("Phase"), value: text("CIV"), description: None },
            Edit::SetCode { activity: text("A3"), code_type: text("Phase"), value: text("CIV") },
            Edit::ChangeLink {
                predecessor: text("A1"), successor: text("A2"),
                link_type: None, new_type: None, lag: span(lag),
            },
            Edit::AddLink { predecessor: text("A1"), successor: text("A3"), link_type: None, lag: None },
        ];
        if milestone {
            edits.push(Edit::SetType { activity: text("A2"), activity_type: Kind::FinishMilestone, duration: None });
        }
        if delete {
            edits.push(Edit::DeleteActivity { activity: text("A2") });
        }
        for edit in edits {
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
fn published_schemas_cover_both_documents() {
    let data = fixture();
    let report = serde_json::to_value(between(&data, &data)).unwrap();
    let schema: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../docs/schemas/diff-commands-1.schema.json"
    ))
    .unwrap();
    assert_eq!(report["schema"], schema["$id"]);
    assert_eq!(
        report.as_object().unwrap().keys().collect::<Vec<_>>(),
        schema["properties"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>()
    );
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
