use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);

#[test]
fn reference_reports_ignore_symbols_inside_string_constants() {
    let w = Workspace::new();
    fs::write(w.0.join("Demo.javap"),"void run();\nCode:\n0: getstatic #1 // Field pkg/C.count:I\n3: ldc #2 // String Method fake\n5: invokevirtual #3 // Method pkg/C.tick:()V\n8: return").unwrap();
    let result = w.run(&["Demo.javap", "--references", "--json"]);
    assert!(result.status.success());
    let refs: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(refs.as_array().unwrap().len(), 2);
    assert_eq!(refs[0]["kind"], "Field");
    assert_eq!(refs[1]["offset"], 5);
}

#[test]
fn project_config_uses_defaults_but_explicit_options_win() {
    let w = Workspace::new();
    fs::write(w.0.join("Demo.java"), "class C {int n;}").unwrap();
    fs::write(
        w.0.join("style.json"),
        r#"{"indent":2,"color":"never","line_ending":"lf"}"#,
    )
    .unwrap();
    let args = ["Demo.java", "--config", "style.json", "--stdout"];
    let result = w.run(&args);
    assert!(result.status.success(), "{result:?}");
    assert!(String::from_utf8(result.stdout)
        .unwrap()
        .contains("\n  int n;"));
    let result = w.run(&[
        "Demo.java",
        "--config",
        "style.json",
        "--stdout",
        "--indent",
        "4",
    ]);
    assert!(String::from_utf8(result.stdout)
        .unwrap()
        .contains("\n    int n;"));
    fs::write(w.0.join("style.json"), r#"{"indent":0}"#).unwrap();
    assert_eq!(w.run(&args).status.code(), Some(2));
    fs::write(w.0.join("style.json"), r#"{"unknown":true}"#).unwrap();
    assert_eq!(w.run(&args).status.code(), Some(2));
}

#[test]
fn label_index_is_printed_without_writing_a_file() {
    let w = Workspace::new();
    fs::write(
        w.0.join("Listing.java"),
        "block8: {\nlbl4:\n// fake:\nbreak block8;\n}\n",
    )
    .unwrap();
    let output = w.run(&["Listing.java", "--labels", "--json"]);
    assert!(output.status.success());
    let labels: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(labels, serde_json::json!([[1, "block8"], [2, "lbl4"]]));
    assert!(!w.0.join("Listing.polose.java").exists());
}

#[test]
fn batch_exclusions_skip_named_directories_and_files() {
    let w = Workspace::new();
    fs::create_dir(w.0.join("generated")).unwrap();
    for name in ["Keep.java", "Skip.java", "generated/Skip.java"] {
        fs::write(w.0.join(name), "class C {}").unwrap();
    }
    let result = w.run(&[
        ".",
        "--recursive",
        "--exclude",
        "generated",
        "--exclude",
        "Skip.java",
    ]);
    assert!(result.status.success(), "{result:?}");
    assert!(w.0.join("Keep.polose.java").exists());
    assert!(!w.0.join("Skip.polose.java").exists());
    assert!(!w.0.join("generated/Skip.polose.java").exists());
    assert_eq!(
        w.run(&[".", "--exclude", "../other"]).status.code(),
        Some(2)
    );
}

#[test]
fn line_ending_mode_is_explicit_and_respected_by_checks() {
    let w = Workspace::new();
    fs::write(w.0.join("Demo.java"), "class C {\r\n    int n;\r\n}\r\n").unwrap();
    assert!(w.run(&["Demo.java", "--check"]).status.success());
    let result = w.run(&["Demo.java", "--stdout", "--line-ending", "lf"]);
    assert!(!result.stdout.contains(&b'\r'));
    assert_eq!(
        w.run(&["Demo.java", "--check", "--line-ending", "lf"])
            .status
            .code(),
        Some(1)
    );
    fs::write(w.0.join("Unix.java"), "class C {}\n").unwrap();
    let result = w.run(&["Unix.java", "--stdout", "--line-ending", "crlf"]);
    assert!(result.stdout.windows(2).any(|b| b == b"\r\n"));
}

#[test]
fn json_reports_are_parseable_for_source_and_bytecode() {
    let w = Workspace::new();
    fs::write(w.0.join("Demo.java"), "class C {int n;}").unwrap();
    let result = w.run(&["Demo.java", "--json"]);
    assert!(result.status.success());
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["kind"], "java");
    assert_eq!(report["changed"], true);
    assert!(report["formatted"].as_str().unwrap().contains("    int n;"));
    fs::write(
        w.0.join("Demo.javap"),
        "void run();\nCode:\n0: ifeq 4\n3: return\n4: return",
    )
    .unwrap();
    let result = w.run(&["Demo.javap", "--json"]);
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["methods"][0]["instructions"][0]["targets"][0], 4);
    assert_eq!(report["methods"][0]["blocks"], serde_json::json!([0, 3, 4]));
}

#[test]
fn diff_shows_changes_without_writing_output() {
    let w = Workspace::new();
    fs::write(w.0.join("Demo.java"), "class C {\nint n;\n}\n").unwrap();
    let result = w.run(&["Demo.java", "--diff", "--quiet"]);
    assert_eq!(result.status.code(), Some(1));
    let diff = String::from_utf8(result.stdout).unwrap();
    assert!(diff.contains("--- Demo.java"));
    assert!(diff.contains("-int n;\n+    int n;"));
    assert!(!w.0.join("Demo.polose.java").exists());
    fs::write(w.0.join("Same.java"), "class C {\n    int n;\n}\n").unwrap();
    let result = w.run(&["Same.java", "--diff"]);
    assert!(result.status.success());
    assert!(result.stdout.is_empty());
}

#[test]
fn preview_escapes_embedded_terminal_commands_but_pipes_preserve_source() {
    let w = Workspace::new();
    let text = "class C {\nString s = \"\x1b[2J\";\n}\n";
    fs::write(w.0.join("Demo.java"), text).unwrap();
    let output = w.run(&["Demo.java", "--tree", "--color", "never"]);
    assert!(output.status.success());
    assert!(!output.stdout.contains(&27));
    assert!(String::from_utf8(output.stdout).unwrap().contains("[2J"));
    let output = w.run(&["Demo.java", "--stdout", "--quiet"]);
    assert!(output.stdout.contains(&27));
    assert_eq!(fs::read_to_string(w.0.join("Demo.java")).unwrap(), text);
}

#[test]
fn missing_explicit_javap_reports_the_selected_path() {
    let w = Workspace::new();
    fs::write(w.0.join("Demo.class"), []).unwrap();
    let output = w.run(&["Demo.class", "--javap", "missing-jdk-tool", "--stdout"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8(output.stderr)
        .unwrap()
        .contains("could not start missing-jdk-tool"));
}

#[test]
fn check_explains_the_first_difference_without_writing_a_file() {
    let w = Workspace::new();
    fs::write(w.0.join("Demo.java"), "class C {\nint n;\n}\n").unwrap();
    let output = w.run(&["Demo.java", "--check"]);
    assert_eq!(output.status.code(), Some(1));
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("differs at line 2"));
    assert!(error.contains("before"));
    assert!(error.contains("after"));
    assert!(output.stdout.is_empty());
    assert!(!w.0.join("Demo.polose.java").exists());
}

#[test]
fn explicit_color_only_styles_logs_and_preview() {
    let w = Workspace::new();
    fs::write(w.0.join("Demo.java"), "class C {}").unwrap();
    let output = w.run(&["Demo.java", "--color", "always", "--tree"]);
    assert!(output.stdout.contains(&27));
    assert!(output.stderr.contains(&27));
    let output = w.run(&["Demo.java", "--color", "always", "--stdout"]);
    assert!(!output.stdout.contains(&27));
    assert!(output.stderr.contains(&27));
    let output = w.run(&["Demo.java", "--color", "never", "--tree"]);
    assert!(!output.stdout.contains(&27));
    assert!(!output.stderr.contains(&27));
}

#[test]
fn preview_ranges_keep_full_file_numbers_and_nesting() {
    let w = Workspace::new();
    fs::write(w.0.join("Demo.java"), "class C {\nint n;\n}").unwrap();
    let output = w.run(&["Demo.java", "--tree", "--lines", "2:2"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "    2  │   int n;\n"
    );
    assert_eq!(
        w.run(&["Demo.java", "--tree", "--lines", "9:10"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        w.run(&["Demo.java", "--tree", "--lines", "2:1"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        w.run(&["Demo.java", "--lines", "1:2"]).status.code(),
        Some(2)
    );
}

#[test]
fn directories_skip_generated_files_and_continue_after_a_collision() {
    let w = Workspace::new();
    fs::create_dir(w.0.join("nested")).unwrap();
    fs::write(w.0.join("One.java"), "class One{}").unwrap();
    fs::write(w.0.join("nested/Two.java"), "class Two{}").unwrap();
    fs::write(w.0.join("One.polose.java"), "preserve me").unwrap();
    assert_eq!(w.run(&[".", "--recursive"]).status.code(), Some(2));
    assert!(w.0.join("nested/Two.polose.java").exists());
    assert!(!w.0.join("One.polose.polose.java").exists());
    assert_eq!(
        fs::read_to_string(w.0.join("One.polose.java")).unwrap(),
        "preserve me"
    );
    assert_eq!(w.run(&[".", "--out", "wrong.java"]).status.code(), Some(2));
    assert!(!w.0.join("wrong.java").exists());
}
struct Workspace(PathBuf);
impl Workspace {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "polose-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_polose"))
            .args(args)
            .current_dir(&self.0)
            .env("NO_COLOR", "1")
            .output()
            .unwrap()
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn refuses_to_replace_source_or_existing_output() {
    let w = Workspace::new();
    fs::write(w.0.join("Demo.java"), "class C {int n;}").unwrap();
    let result = w.run(&["Demo.java"]);
    assert!(result.status.success(), "{:?}", result);
    let saved = fs::read(w.0.join("Demo.polose.java")).unwrap();
    assert!(w.run(&["Demo.polose.java", "--check"]).status.success());
    assert_eq!(
        fs::read_to_string(w.0.join("Demo.java")).unwrap(),
        "class C {int n;}"
    );
    assert_eq!(w.run(&["Demo.java"]).status.code(), Some(2));
    assert_eq!(fs::read(w.0.join("Demo.polose.java")).unwrap(), saved);
    assert_eq!(
        w.run(&["Demo.java", "--out", "Demo.java"]).status.code(),
        Some(2)
    );
}

#[test]
fn pipes_are_plain_text_and_errors_have_distinct_status() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_polose"))
        .args(["-", "--stdout", "--quiet"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"class C {int n;}")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "class C {\n    int n;\n}\n"
    );
    assert!(output.stderr.is_empty());
    let w = Workspace::new();
    assert_eq!(w.run(&["not-found.java"]).status.code(), Some(2));
    fs::write(w.0.join("Demo.java"), "class C {int n;}").unwrap();
    assert_eq!(w.run(&["Demo.java", "--check"]).status.code(), Some(1));
}

#[test]
fn saved_bytecode_works_without_launching_javap() {
    let w = Workspace::new();
    fs::write(w.0.join("Demo.javap"),"void run();\nCode:\n0: iconst_0\n1: ifeq 5\n4: return\n5: return\nLineNumberTable:\nline 7: 0").unwrap();
    let output = w.run(&["Demo.javap", "--stdout", "--method", "run"]);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("ifeq → B0005"));
    assert!(text.contains("otherwise → B0004"));
    assert!(text.contains("line 7"));
    assert_eq!(
        w.run(&["Demo.javap", "--method", "missing"]).status.code(),
        Some(2)
    );
}
