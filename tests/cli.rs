use std::process::Command;
#[test]
fn standalone_commands() {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_typeport"))
            .args(args)
            .env("XDG_CONFIG_HOME", dir.path())
            .env("APPDATA", dir.path())
            .output()
            .unwrap()
    };
    for args in [
        &["--update", "--version"][..],
        &["serve", "--update"],
        &["--update", "revoke"],
        &["serve", "--host", "0.0.0.0"],
        &["--update=false"],
        &["--unknown"],
    ] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stderr.is_ascii());
    }
    assert_eq!(
        String::from_utf8(run(&["--version"]).stdout)
            .unwrap()
            .trim(),
        env!("TYPEPORT_VERSION")
    );
    assert!(run(&["--help"]).status.success());
    assert!(run(&["revoke"]).status.success());
    assert_eq!(dir.path().read_dir().unwrap().count(), 0);
}
