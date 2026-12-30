use std::process::Command;

#[test]
fn executable_reports_the_package_version_and_exits() {
    let output = Command::new(env!("CARGO_BIN_EXE_chesnov-desktop"))
        .arg("--version")
        .output()
        .expect("start chesnov-desktop");

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        format!("chesnov-desktop {}", env!("CARGO_PKG_VERSION"))
    );
}
