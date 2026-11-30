use self_devkits::business::{
    documents::MAX_INPUT,
    env_diff::{self, Source},
};

#[test]
fn parses_literal_properties_comments_bom_crlf_and_duplicate_keys() {
    let input = "\u{feff}# local settings\r\n  ! comment\r\n\r\n  HOST =localhost\r\nTOKEN=a=b==\r\nQUOTED=\"hello # world\"\r\nSPACE=  padded  \r\nEMPTY=\r\nHOST=production\r\nUNICODE=Tiếng Việt 🔐";
    let properties = env_diff::parse(input).unwrap();
    let values: Vec<_> = properties
        .iter()
        .map(|p| (p.key.as_str(), p.value.as_str()))
        .collect();
    assert_eq!(
        values,
        vec![
            ("HOST", "production"),
            ("TOKEN", "a=b=="),
            ("QUOTED", "\"hello # world\""),
            ("SPACE", "  padded  "),
            ("EMPTY", ""),
            ("UNICODE", "Tiếng Việt 🔐"),
        ]
    );
}

#[test]
fn union_is_ordered_and_defaults_to_file1_even_for_file2_only_keys() {
    let first = env_diff::parse("SAME=yes\nDIFFERENT=old\nLEFT=left\nEMPTY=\n").unwrap();
    let second = env_diff::parse("RIGHT=right\nDIFFERENT=new\nSAME=yes\nEMPTY=filled").unwrap();
    let rows = env_diff::reconcile(&first, &second);
    assert_eq!(
        rows.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(),
        ["SAME", "DIFFERENT", "LEFT", "EMPTY", "RIGHT"]
    );
    assert!(rows.iter().all(|r| r.selected == Source::File1));
    assert_eq!(rows[2].values, [Some("left".into()), None]);
    assert_eq!(rows[3].values, [Some(String::new()), Some("filled".into())]);
    assert_eq!(rows[4].values, [None, Some("right".into())]);
    assert_eq!(
        env_diff::serialize(&rows),
        "SAME=yes\nDIFFERENT=old\nLEFT=left"
    );
}

#[test]
fn selection_and_manual_edits_drive_export_skipping_empty_and_missing_values() {
    let first = env_diff::parse("HOST=localhost\nLEFT=left\nTOKEN=first").unwrap();
    let second = env_diff::parse("HOST=production\nTOKEN=second\nRIGHT=right").unwrap();
    let mut rows = env_diff::reconcile(&first, &second);
    rows[0].select(Source::File2);
    rows[1].select(Source::File2);
    rows[2].value = "\"custom=a=b # literal\"".into();
    rows[3].select(Source::File2);
    assert_eq!(
        env_diff::serialize(&rows),
        "HOST=production\nTOKEN=\"custom=a=b # literal\"\nRIGHT=right"
    );
    rows[2].select(Source::File1);
    assert_eq!(rows[2].value, "first");
    rows[0].value.clear();
    assert_eq!(env_diff::serialize(&rows), "TOKEN=first\nRIGHT=right");
}

#[test]
fn handles_empty_inputs_and_rejects_malformed_lines_without_echoing_values() {
    assert!(env_diff::parse(" \n# comment\n! comment")
        .unwrap()
        .is_empty());
    let first = env_diff::parse("KEY=value").unwrap();
    assert_eq!(
        env_diff::serialize(&env_diff::reconcile(&first, &[])),
        "KEY=value"
    );
    assert_eq!(env_diff::serialize(&env_diff::reconcile(&[], &first)), "");
    assert_eq!(env_diff::serialize(&env_diff::reconcile(&[], &[])), "");
    for (input, line) in [
        ("OK=1\nsensitive-missing-separator", 2),
        ("=sensitive-empty-key", 1),
        ("KEY=sensitive\0value", 1),
        ("KEY=sensitive\rvalue", 1),
    ] {
        let error = env_diff::parse(input).unwrap_err();
        assert!(error.contains(&format!("Line {line}:")), "{error}");
        assert!(!error.contains("sensitive"));
    }
    assert!(env_diff::parse(&format!("KEY={}", "x".repeat(MAX_INPUT))).is_err());
}

#[test]
fn copy_skips_null_results_and_preserves_zero_false_quoted_and_padded_strings() {
    let first = env_diff::parse("EMPTY=\nSPACE= \t \nNULL=null\nPADDED_NULL= NuLl \t\nZERO=0\nFALSE=false\nQUOTED=\"null\"\nSINGLE_QUOTED='null'\nQUOTED_EMPTY=\"\"\nPADDED=  keep this  \nLAST=null").unwrap();
    let second = env_diff::parse("ONLY_IN_FILE2=value").unwrap();
    let mut rows = env_diff::reconcile(&first, &second);
    assert_eq!(env_diff::serialize(&rows), "ZERO=0\nFALSE=false\nQUOTED=\"null\"\nSINGLE_QUOTED='null'\nQUOTED_EMPTY=\"\"\nPADDED=  keep this  ");
    rows[0].value = "restored".into();
    assert!(env_diff::serialize(&rows).starts_with("EMPTY=restored\nZERO=0"));
    for row in &mut rows {
        row.value = " null ".into();
    }
    assert_eq!(env_diff::serialize(&rows), "");
}
