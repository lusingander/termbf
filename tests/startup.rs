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
