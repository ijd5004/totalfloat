use super::*;
use crate::raw;

fn fixture() -> RawXer {
    raw::read(include_bytes!("../../../../fixtures/xer/model-mapping.xer").as_slice()).unwrap()
}

#[test]
fn export_precision_recognition_is_exact_at_the_tokens_scale() {
    for (text, minute) in [
        ("7.816667", 469),
        ("6.166666", 370),
        ("-6.166667", -370),
        ("-6.166666", -370),
        ("0.0166667", 1),
        ("0.0166666", 1),
        ("0.0166666666666666666666666666666666666667", 1),
    ] {
        assert_eq!(
            text.parse::<Decimal>().unwrap().export_minutes(),
            Some(m::Minutes::new(minute)),
            "{text}"
        );
    }
    for text in [
        "0.01667",
        "0.016668",
        "0.0166660",
        "0.01",
        "0.000001",
        "1e-64",
        "99999999999999999999999999999999999999",
    ] {
        assert_eq!(
            text.parse::<Decimal>().unwrap().export_minutes(),
            None,
            "{text}"
        );
    }
}

/// TF-012 items 4 and 7: an empty lag is zero, a fraction of a minute is the
/// nearest minute, and a lag that isn't a number of hours, or has more than
/// 38 decimal places, or is too large, leaves its relationship out.
#[test]
fn empty_relationship_lag_is_zero_but_malformed_lag_is_omitted() {
    let too_precise = format!("0.{}1", "0".repeat(38));
    for (token, lag) in [
        ("", Some(0)),
        ("0.016667", Some(1)),
        ("0.01", Some(1)),
        ("bad", None),
        (" ", None),
        (too_precise.as_str(), None),
        ("99999999999999999999.004", None),
    ] {
        let mut raw = fixture();
        let t = raw.table_index("TASKPRED").unwrap();
        let c = raw.tables()[t].field_index("lag_hr_cnt").unwrap();
        raw.set_cell(t, 0, c, token).unwrap();
        let (schedules, report) = to_model(&raw);
        assert_eq!(
            schedules[0]
                .relationships
                .get(&m::RelationshipId(1001))
                .map(|r| r.lag.get()),
            lag,
            "{token}"
        );
        let row = RowRef { table: t, row: 0 };
        assert_eq!(report.omitted.contains(&row), lag.is_none(), "{token}");
        assert_eq!(
            report.rounded_lags.contains_key(&row),
            token == "0.01",
            "{token}"
        );
    }
}

/// TF-012 item 4: each lag that is a fraction of a minute is read as the
/// nearest minute, half a minute away from zero, with a warning that names
/// its row and no values.
#[test]
fn a_fraction_of_a_minute_is_read_as_the_nearest_minute_with_a_warning() {
    let raw = raw::read(include_bytes!("../../../../fixtures/xer/sub-minute-lags.xer").as_slice())
        .unwrap();
    let (schedules, report) = to_model(&raw);
    let lags: Vec<(u64, i64)> = schedules[0]
        .relationships
        .values()
        .map(|r| (r.id.0, r.lag.get()))
        .collect();
    assert_eq!(lags, [(1, 60), (2, 158), (3, 149), (4, -149)]);
    assert!(report.omitted.is_empty());
    let table = raw.table_index("TASKPRED").unwrap();
    let rounded: Vec<(usize, i64)> = report
        .rounded_lags
        .iter()
        .map(|(row, minutes)| {
            assert_eq!(row.table, table);
            (row.row, minutes.get())
        })
        .collect();
    assert_eq!(rounded, [(1, 158), (2, 149), (3, -149)]);
    assert_eq!(report.counts[&DiagnosticKind::RoundedValue], 3);
    let warnings: Vec<&Diagnostic> = report
        .details
        .iter()
        .filter(|d| d.kind == DiagnosticKind::RoundedValue)
        .collect();
    assert_eq!(warnings.len(), 3);
    for (warning, row) in warnings.iter().zip(1..) {
        assert_eq!(warning.source, Some(RowRef { table, row }));
        assert_eq!(warning.field, "lag_hr_cnt");
        assert!(!warning.message.contains("2.64"), "{}", warning.message);
    }
}

/// TF-012 items 4 and 7: a relationship with a rounded lag that is left out
/// for another reason, here an end activity that isn't in the file, isn't
/// listed as read.
#[test]
fn a_rounded_lag_on_a_row_left_out_is_not_listed_as_read() {
    let mut raw =
        raw::read(include_bytes!("../../../../fixtures/xer/sub-minute-lags.xer").as_slice())
            .unwrap();
    let table = raw.table_index("TASKPRED").unwrap();
    let column = raw.tables()[table].field_index("task_id").unwrap();
    raw.set_cell(table, 1, column, "99").unwrap();
    let (_, report) = to_model(&raw);
    let row = RowRef { table, row: 1 };
    assert!(report.omitted.contains(&row));
    assert!(!report.rounded_lags.contains_key(&row));
    assert_eq!(report.rounded_lags.len(), 2);
}

#[test]
fn synthetic_multi_project_fixture_maps_all_entities_and_provenance() {
    let raw = fixture();
    let (schedules, report) = to_model(&raw);
    assert_eq!(schedules.len(), 2);
    assert_eq!(report.skipped_rows, 0);
    assert_eq!(report.non_whole_minute_hour_fields.len(), 0);
    let first = &schedules[0];
    let second = &schedules[1];
    assert_eq!(first.project.id, m::ProjectId(1));
    assert_eq!(first.project.name.as_deref(), Some("Synthetic Project One"));
    assert_eq!(first.activities.len(), 2);
    assert_eq!(second.activities.len(), 1);
    assert_eq!(first.relationships.len(), 3);
    assert_eq!(second.relationships.len(), 1);
    assert!(first.is_external(&first.relationships[&m::RelationshipId(1002)]));
    assert_eq!(
        first.relationships[&m::RelationshipId(1003)].predecessor_project,
        m::ProjectId(99)
    );
    assert_eq!(first.wbs[&m::WbsId(11)].parent, None);
    let activity = &first.activities[&m::ActivityId(101)];
    assert_eq!(activity.activity_type, m::ActivityType::TaskDependent);
    assert_eq!(activity.status, m::ActivityStatus::InProgress);
    assert_eq!(
        activity.original_duration,
        "8.0000"
            .parse::<Decimal>()
            .unwrap()
            .checked_minutes()
            .unwrap()
    );
    assert_eq!(
        activity.stored.total_float,
        "-1.5".parse::<Decimal>().unwrap().checked_minutes()
    );
    assert_eq!(
        activity.actual_start,
        Some("2026-01-01 08:00".parse().unwrap())
    );
    assert_ne!(activity.planned_start, activity.stored.early_start);
    assert_eq!(
        activity.codes[&m::ActivityCodeTypeId(701)],
        m::ActivityCodeId(711)
    );
    assert_eq!(activity.udfs[&m::UdfTypeId(902)], m::UdfValue::Number(1.25));
    assert_eq!(
        first.project.udfs[&m::UdfTypeId(901)],
        m::UdfValue::Text("Synthetic note".into())
    );
    assert!(matches!(
        first.wbs[&m::WbsId(12)].udfs[&m::UdfTypeId(903)],
        m::UdfValue::Date(_)
    ));
    assert_eq!(first.resources.len(), 2);
    assert_eq!(second.resources.len(), 1);
    assert_eq!(
        first.resources[&m::ResourceId(501)].parent,
        Some(m::ResourceId(500))
    );
    assert_eq!(
        first.resources[&m::ResourceId(501)].udfs[&m::UdfTypeId(904)],
        m::UdfValue::Number(2.5)
    );
    assert_eq!(
        first.assignments[&m::AssignmentId(801)].udfs[&m::UdfTypeId(905)],
        m::UdfValue::Text("Synthetic assignment".into())
    );
    assert_eq!(first.activity_codes.len(), 2);
    assert!(
        !first
            .activity_code_types
            .contains_key(&m::ActivityCodeTypeId(702))
    );
    assert_eq!(
        second.project.options.out_of_sequence,
        m::OutOfSequenceMode::ProgressOverride
    );
    assert_eq!(
        second.project.options.lag_calendar,
        m::LagCalendar::Successor
    );
    assert_eq!(
        second.project.options.critical,
        m::CriticalDefinition::LongestPath
    );
    assert_eq!(
        second.project.options.float_paths.mode,
        m::FloatPathMode::FreeFloat
    );
    check_provenance(&raw, &schedules);
}

fn check_provenance(raw: &RawXer, schedules: &[m::Schedule]) {
    for schedule in schedules {
        assert_eq!(schedule.validate(), []);
        let source = RowRef::from_source_ref(schedule.project.source.unwrap()).unwrap();
        assert_eq!(raw.tables()[source.table].name, "PROJECT");
        for activity in schedule.activities.values() {
            let source = RowRef::from_source_ref(activity.source.unwrap()).unwrap();
            assert_eq!(raw.tables()[source.table].name, "TASK");
            assert_eq!(
                raw.tables()[source.table].rows[source.row]
                    .get(0)
                    .unwrap()
                    .parse::<u64>()
                    .unwrap(),
                activity.id.0
            );
        }
        for calendar in schedule.calendars.values() {
            assert!(calendar.source.is_some());
        }
        for resource in schedule.resources.values() {
            assert!(resource.source.is_some());
        }
        for assignment in schedule.assignments.values() {
            assert!(assignment.source.is_some());
        }
        for code in schedule.activity_codes.values() {
            assert!(code.source.is_some());
        }
        for definition in schedule.udf_types.values() {
            assert!(definition.source.is_some());
        }
    }
    let mut bytes = Vec::new();
    raw.write(&mut bytes).unwrap();
    assert_eq!(bytes, raw.source());
}

#[test]
fn strict_minute_conversion_never_rounds_or_invents_required_duration() {
    let mut raw = fixture();
    let task = raw.table_index("TASK").unwrap();
    let column = raw.tables()[task]
        .field_index("target_drtn_hr_cnt")
        .unwrap();
    raw.set_cell(task, 0, column, "0.01").unwrap();
    let (schedules, report) = to_model(&raw);
    assert!(!schedules[0].activities.contains_key(&m::ActivityId(101)));
    assert_eq!(report.skipped_rows, 1);
    assert_eq!(
        report.non_whole_minute_hour_fields["TASK.target_drtn_hr_cnt"],
        1
    );
    assert!(
        report
            .details
            .iter()
            .any(|d| d.kind == DiagnosticKind::SkippedRow
                && d.source
                    == Some(RowRef {
                        table: task,
                        row: 0
                    }))
    );
    assert_eq!(raw.tables()[task].rows[0].get(column), Some("0.01"));
}

#[test]
fn omitted_rows_are_listed_once_even_with_several_bad_fields() {
    let mut raw = fixture();
    let task = raw.table_index("TASK").unwrap();
    let t = &raw.tables()[task];
    let original = t.field_index("target_drtn_hr_cnt").unwrap();
    let remaining = t.field_index("remain_drtn_hr_cnt").unwrap();
    raw.set_cell(task, 0, original, "0.01").unwrap();
    raw.set_cell(task, 0, remaining, "0.01").unwrap();
    let (schedules, report) = to_model(&raw);
    let at = RowRef {
        table: task,
        row: 0,
    };
    assert!(report.omitted.contains(&at));
    assert_eq!(report.skipped_rows, 1, "one row, however many bad fields");
    // Every TASK row is either an activity or listed as omitted.
    let mapped: usize = schedules.iter().map(|s| s.activities.len()).sum();
    let omitted = report.omitted.iter().filter(|r| r.table == task).count();
    assert_eq!(mapped + omitted, raw.tables()[task].rows.len());
}

#[test]
fn optional_nonminute_float_remains_raw_instead_of_fabricated_minutes() {
    let mut raw = fixture();
    let task = raw.table_index("TASK").unwrap();
    let column = raw.tables()[task]
        .field_index("total_float_hr_cnt")
        .unwrap();
    raw.set_cell(task, 0, column, "0.01").unwrap();
    let (schedules, report) = to_model(&raw);
    assert_eq!(schedules[0].activities.len(), 2);
    assert_eq!(
        schedules[0].activities[&m::ActivityId(101)]
            .stored
            .total_float,
        None
    );
    assert_eq!(
        report.non_whole_minute_hour_fields["TASK.total_float_hr_cnt"],
        1
    );
}

#[test]
fn missing_options_use_documented_defaults_and_unlimited_paths_are_explicit() {
    let mut raw = fixture();
    let table = raw.table_index("SCHEDOPTIONS").unwrap();
    let column = raw.tables()[table]
        .field_index("limit_multiple_longest_path_calc")
        .unwrap();
    raw.set_cell(table, 0, column, "N").unwrap();
    let (schedules, _) = to_model(&raw);
    assert_eq!(schedules[0].project.options.float_paths.max_paths, None);
    let raw = raw::read(
        b"ERMHDR\n%T\tPROJECT\n%F\tproj_id\tproj_short_name\n%R\t1\tSYN\n%E\n".as_slice(),
    )
    .unwrap();
    let (schedules, report) = to_model(&raw);
    assert_eq!(schedules[0].project.options, m::ScheduleOptions::default());
    assert!(report.counts[&DiagnosticKind::DefaultedOption] > 0);
}

#[test]
fn float_type_codes_map_and_unknown_codes_are_reported() {
    for (code, expected) in [
        ("FT_FF", m::FloatType::FinishFloat),
        ("FT_SS", m::FloatType::StartFloat),
        ("FT_Min", m::FloatType::SmallestFloat),
    ] {
        let mut raw = fixture();
        let table = raw.table_index("SCHEDOPTIONS").unwrap();
        let column = raw.tables()[table].field_index("sched_float_type").unwrap();
        raw.set_cell(table, 0, column, code).unwrap();
        let (schedules, report) = to_model(&raw);
        assert_eq!(schedules[0].project.options.float_type, expected);
        assert!(!report.counts.contains_key(&DiagnosticKind::DefaultedOption));
    }

    let mut raw = fixture();
    let table = raw.table_index("SCHEDOPTIONS").unwrap();
    let column = raw.tables()[table].field_index("sched_float_type").unwrap();
    raw.set_cell(table, 0, column, "FT_Unknown").unwrap();
    let (schedules, report) = to_model(&raw);
    assert_eq!(
        schedules[0].project.options.float_type,
        m::FloatType::FinishFloat
    );
    assert_eq!(report.counts[&DiagnosticKind::DefaultedOption], 1);
}

#[test]
fn upper_case_lag_calendar_code_is_reported_not_guessed() {
    let mut raw = fixture();
    let table = raw.table_index("SCHEDOPTIONS").unwrap();
    let column = raw.tables()[table]
        .field_index("sched_calendar_on_relationship_lag")
        .unwrap();
    raw.set_cell(table, 0, column, "RCAL_SUCCESSOR").unwrap();
    let (schedules, report) = to_model(&raw);
    assert_eq!(
        schedules[0].project.options.lag_calendar,
        m::ScheduleOptions::default().lag_calendar
    );
    assert_eq!(report.counts[&DiagnosticKind::DefaultedOption], 1);
}

#[test]
fn missing_predecessor_project_uses_raw_ownership_even_if_activity_cannot_map() {
    let mut raw = fixture();
    let pred = raw.table_index("TASKPRED").unwrap();
    let project_column = raw.tables()[pred].field_index("pred_proj_id").unwrap();
    raw.set_cell(pred, 1, project_column, "").unwrap();
    let task = raw.table_index("TASK").unwrap();
    let duration_column = raw.tables()[task]
        .field_index("target_drtn_hr_cnt")
        .unwrap();
    raw.set_cell(task, 0, duration_column, "0.01").unwrap();
    let (schedules, report) = to_model(&raw);
    assert!(!schedules[0].activities.contains_key(&m::ActivityId(101)));
    // Project 1's copy would point at the omitted activity 101, so strict
    // conversion omits it there (no dangling references) and says so.
    assert!(
        !schedules[0]
            .relationships
            .contains_key(&m::RelationshipId(1002))
    );
    assert!(report.omitted.contains(&RowRef {
        table: pred,
        row: 1
    }));
    // Project 2 keeps it as an external relationship whose predecessor
    // project was inferred from raw TASK ownership.
    assert_eq!(
        schedules[1].relationships[&m::RelationshipId(1002)].predecessor_project,
        m::ProjectId(1)
    );
    assert_eq!(report.counts[&DiagnosticKind::InferredProject], 1);
    for schedule in &schedules {
        assert_eq!(schedule.validate(), Vec::new());
    }
}

#[test]
fn unknown_codes_or_missing_identity_never_get_synthetic_ids() {
    let mut raw = fixture();
    let task = raw.table_index("TASK").unwrap();
    let code = raw.tables()[task].field_index("task_type").unwrap();
    raw.set_cell(task, 0, code, "TT_Future").unwrap();
    let (schedules, report) = to_model(&raw);
    assert!(!schedules[0].activities.contains_key(&m::ActivityId(101)));
    assert!(report.skipped_rows > 0);
    let project = raw.table_index("PROJECT").unwrap();
    raw.set_cell(project, 0, 0, "").unwrap();
    let (schedules, report) = to_model(&raw);
    assert_eq!(schedules.len(), 1);
    assert_eq!(schedules[0].project.id, m::ProjectId(2));
    assert!(report.skipped_fields["proj_id"] > 0);
}

#[test]
fn whole_minutes_outside_model_range_are_separate_from_fractional_minutes() {
    let value = "1e38".parse::<Decimal>().unwrap();
    assert!(value.is_whole_minutes());
    assert_eq!(value.checked_minutes(), None);
    let mut raw = fixture();
    let task = raw.table_index("TASK").unwrap();
    let column = raw.tables()[task]
        .field_index("target_drtn_hr_cnt")
        .unwrap();
    raw.set_cell(task, 0, column, "1e38").unwrap();
    let (_, report) = to_model(&raw);
    assert_eq!(report.non_whole_minute_hour_fields.len(), 0);
    assert_eq!(
        report.out_of_range_hour_fields["TASK.target_drtn_hr_cnt"],
        1
    );
}

fn with_cell(table: &str, field: &str, value: &str) -> RawXer {
    let bytes = include_bytes!("../../../../fixtures/xer/model-mapping.xer");
    let mut raw = raw::read(bytes.as_slice()).unwrap();
    let index = raw.table_index(table).unwrap();
    let column = raw.tables()[index].field_index(field).unwrap();
    raw.set_cell(index, 0, column, value).unwrap();
    raw
}

/// A negative activity duration is damage to the file, so its row is left
/// out; zero and positive durations read, and a lag may still be negative.
#[test]
fn a_negative_activity_duration_leaves_its_row_out() {
    for field in ["target_drtn_hr_cnt", "remain_drtn_hr_cnt"] {
        for (value, kept) in [("-40", false), ("0", true), ("8", true)] {
            let raw = with_cell("TASK", field, value);
            let (schedules, report) = to_model(&raw);
            let at = RowRef {
                table: raw.table_index("TASK").unwrap(),
                row: 0,
            };
            assert_eq!(!report.omitted.contains(&at), kept, "{field} {value}");
            assert_eq!(
                schedules[0].activities.contains_key(&m::ActivityId(101)),
                kept,
                "{field} {value}"
            );
            let said = report.details.iter().any(|d| {
                d.source == Some(at) && d.field == field && d.message.contains("negative")
            });
            assert_eq!(said, !kept, "{field} {value}");
        }
    }
    let raw = with_cell("TASKPRED", "lag_hr_cnt", "-8");
    let (schedules, _) = to_model(&raw);
    assert_eq!(
        schedules[0].relationships[&m::RelationshipId(1001)].lag,
        m::Minutes::new(-480)
    );
}

#[test]
fn an_unreadable_scheduling_date_leaves_its_row_out() {
    for (field, value) in [
        ("act_start_date", "not a date"),
        ("expect_end_date", "not a date"),
        ("cstr_date", "not a date"),
        ("cstr_type", "CS_Unknown"),
    ] {
        let raw = with_cell("TASK", field, value);
        let (_, diagnostics) = to_model(&raw);
        assert_eq!(diagnostics.skipped_fields.get(field), Some(&1), "{field}");
    }
}

#[test]
fn an_empty_date_and_an_unreadable_stored_date_keep_their_row() {
    for (field, value) in [("act_start_date", ""), ("early_start_date", "not a date")] {
        let raw = with_cell("TASK", field, value);
        assert!(to_model(&raw).1.omitted.is_empty(), "{field}");
    }
}

/// `fixtures/xer/usage.xer`, priced in US dollars at an exchange rate of 1,
/// with its header naming `currency` and a second `CURRTYPE` row with
/// `curr_type` and `curr_short_name` `second`, at 0.9 to the dollar.
fn priced_with(currency: &str, second: (&str, &str)) -> Vec<m::Schedule> {
    let (curr_type, short_name) = second;
    let text = std::str::from_utf8(include_bytes!("../../../../fixtures/xer/usage.xer"))
        .unwrap()
        .replacen(
            "Project Management\tUSD\r\n",
            &format!("Project Management\t{currency}\r\n"),
            1,
        )
        .replacen(
            "\tUSD\t3\t1\r\n",
            &format!("\tUSD\t3\t1\r\n%R\t2\t2\tE\t,\t.\t1.1E\t-1.1E\t{curr_type}\t{short_name}\t3\t0.9\r\n"),
            1,
        );
    to_model(&raw::read(text.as_bytes()).unwrap()).0
}

/// `priced_with`, the second row for euros.
fn priced_in(currency: &str) -> Vec<m::Schedule> {
    priced_with(currency, ("Euro", "eur"))
}

fn currency_of(schedules: &[m::Schedule]) -> Option<m::CurrencyCode> {
    assert_ne!(schedules.len(), 0);
    let currency = schedules[0].project.currency;
    assert!(schedules.iter().all(|s| s.project.currency == currency));
    currency
}

/// TF-003, item 7: the header names the currency, which a `CURRTYPE` row
/// has, matched in any case, and read in capitals.
#[test]
fn the_header_s_currency_is_the_schedule_s() {
    let code = |text| m::CurrencyCode::parse(text);
    for (named, expected) in [
        ("EUR", code("EUR")),
        ("Eur", code("EUR")),
        ("USD", code("USD")),
        ("", None),
    ] {
        assert_eq!(currency_of(&priced_in(named)), expected, "{named:?}");
    }
    // The fixture as it is names US dollars.
    let (schedules, _) = to_model(
        &raw::read(include_bytes!("../../../../fixtures/xer/usage.xer").as_slice()).unwrap(),
    );
    assert_eq!(schedules[0].project.currency, code("USD"));
}

/// TF-003, item 7 (a): a header currency of three letters that no
/// `CURRTYPE` row has is the schedule's, as in a file with no `CURRTYPE`
/// table.
#[test]
fn a_header_currency_no_row_has_is_still_the_schedule_s() {
    assert_eq!(
        currency_of(&priced_in("GBP")),
        m::CurrencyCode::parse("GBP")
    );
    // `model-mapping.xer` has no `CURRTYPE` table, and its header names USD.
    let (schedules, _) = to_model(&fixture());
    assert_eq!(currency_of(&schedules), m::CurrencyCode::parse("USD"));
}

/// TF-003, item 7 (b): where the header names a row whose short name isn't
/// a currency code, the row's `curr_type` is, when it has a code's form.
#[test]
fn a_row_s_currency_type_stands_in_for_a_short_name_that_isn_t_a_code() {
    assert_eq!(
        currency_of(&priced_with("EP", ("EGP", "EP"))),
        m::CurrencyCode::parse("EGP")
    );
    assert_eq!(
        currency_of(&priced_with("ep", ("egp", "EP"))),
        m::CurrencyCode::parse("EGP")
    );
}

/// TF-003, item 7 (c): with no code in the header or its row, the schedule
/// has no currency: a currency's name isn't looked up, and no other row is
/// used.
#[test]
fn with_no_code_in_the_header_or_its_row_there_is_no_currency() {
    for (named, second) in [
        // A name no row has, with no code's form.
        ("EP", ("Euro", "eur")),
        // A row whose type is a currency's name.
        ("KD", ("Kuwaiti Dinar", "KD")),
        // A header that names nothing.
        ("", ("Euro", "eur")),
    ] {
        assert_eq!(currency_of(&priced_with(named, second)), None, "{named:?}");
    }
}

/// TF-003, item 7: the header's currency is taken over the row with an
/// exchange rate of 1, the base currency, here US dollars.
#[test]
fn the_header_s_currency_is_taken_over_the_base_currency() {
    // The header's row, at 0.9, has a code for its short name.
    assert_eq!(
        currency_of(&priced_in("eur")),
        m::CurrencyCode::parse("EUR")
    );
    // Its row has a code only for its type.
    assert_eq!(
        currency_of(&priced_with("EP", ("EGP", "EP"))),
        m::CurrencyCode::parse("EGP")
    );
}
