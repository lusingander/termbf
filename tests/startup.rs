use std::process::Command;

#[test]
fn invalid_source_exits_before_entering_the_tui() {
    let output = Command::new(env!("CARGO_BIN_EXE_termbf"))
        .args(["--source", "tests/data/unmatched.bf"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap().trim_end(),
        "tests/data/unmatched.bf:2:4: unmatched ']'"
    );
}

#[test]
fn rejects_invalid_cell_counts_before_entering_the_tui() {
    for cells in ["0", "16777217", "18446744073709551616"] {
        let output = Command::new(env!("CARGO_BIN_EXE_termbf"))
            .args(["--source", "bf/hello.bf", "--cells", cells])
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("--cells")
        );
    }
}

#[test]
fn startup_accepts_an_optional_source_and_reports_missing_terminal() {
    for args in [vec![], vec!["--source", "bf/hello.bf"]] {
        let output = Command::new(env!("CARGO_BIN_EXE_termbf"))
            .args(args)
            .output()
            .unwrap();
        assert!(output.stdout.is_empty());
        assert_eq!(output.status.code(), Some(1));
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("requires an interactive terminal")
        );
    }
}
