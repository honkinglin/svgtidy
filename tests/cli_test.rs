//! Runs the command line program.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const INPUT: &str = r#"<svg><title>a</title><rect width="9.1234" height="9"/></svg>"#;
const OPTIMIZED: &str = r#"<svg><path d="M0 0h9.123v9H0z"/></svg>"#;

/// A directory for one test, with these files.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let dir = Dir(dir);
        for (path, content) in files {
            let path = dir.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        dir
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap()
    }

    fn exists(&self, path: &str) -> bool {
        self.0.join(path).exists()
    }

    /// Runs with these arguments. Returns whether it succeeded, stdout and stderr.
    fn run(&self, args: &[&str]) -> (bool, String, String) {
        self.run_with_stdin(args, "")
    }

    fn run_with_stdin(&self, args: &[&str], stdin: &str) -> (bool, String, String) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_svgtidy"))
            .args(args)
            .current_dir(&self.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // It may exit without reading stdin.
        let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
        let output = child.wait_with_output().unwrap();
        (
            output.status.success(),
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    }
}

#[test]
fn single_file() {
    let dir = Dir::new("single_file", &[("a.svg", INPUT)]);
    let (ok, stdout, _) = dir.run(&["a.svg"]);
    assert!(ok);
    assert_eq!(stdout, format!("{OPTIMIZED}\n"));

    let (ok, stdout, _) = dir.run(&["a.svg", "-o", "new/b.svg"]);
    assert!(ok);
    assert_eq!(dir.read("new/b.svg"), OPTIMIZED);
    assert_eq!(stdout, "a.svg: 60 B -> 38 B (-36.7%)\n");

    // Into a directory that exists.
    assert!(dir.run(&["a.svg", "-o", "new", "--quiet"]).0);
    assert_eq!(dir.read("new/a.svg"), OPTIMIZED);
    assert_eq!(dir.read("a.svg"), INPUT);

    let (ok, _, stderr) = dir.run(&["missing.svg"]);
    assert!(!ok);
    assert!(stderr.contains("Could not read missing.svg"), "{stderr}");
}

#[test]
fn stdin() {
    let dir = Dir::new("stdin", &[]);
    let (ok, stdout, _) = dir.run_with_stdin(&["-"], INPUT);
    assert!(ok);
    assert_eq!(stdout, format!("{OPTIMIZED}\n"));
    assert!(dir.run_with_stdin(&["-", "-o", "a.svg"], INPUT).0);
    assert_eq!(dir.read("a.svg"), OPTIMIZED);
    assert!(!dir.run_with_stdin(&["-", "--check"], INPUT).0);
    assert!(dir.run_with_stdin(&["-", "--check"], OPTIMIZED).0);

    let (ok, stdout, stderr) = dir.run_with_stdin(&["-"], "<svg>");
    assert!(!ok);
    assert_eq!(stdout, "");
    assert!(stderr.starts_with("Error: stdin: Parse error"), "{stderr}");
}

#[test]
fn directories_and_globs() {
    let dir = Dir::new(
        "directories",
        &[
            ("icons/a.svg", INPUT),
            ("icons/deep/b.SVG", INPUT),
            ("icons/c.txt", INPUT),
        ],
    );
    let (ok, _, stderr) = dir.run(&["icons"]);
    assert!(!ok);
    assert!(stderr.contains("--in-place"), "{stderr}");

    let (ok, stdout, _) = dir.run(&["icons", "-o", "dist"]);
    assert!(ok);
    assert_eq!(dir.read("dist/a.svg"), OPTIMIZED);
    assert_eq!(dir.read("dist/deep/b.SVG"), OPTIMIZED);
    assert!(!dir.exists("dist/c.txt"));
    assert!(
        stdout.ends_with("\n2 files: 120 B -> 76 B (-36.7%)\n"),
        "{stdout}"
    );

    assert!(dir.run(&["icons/**/*.[sS]*", "-o", "globbed"]).0);
    assert_eq!(dir.read("globbed/deep/b.SVG"), OPTIMIZED);
    let (ok, _, stderr) = dir.run(&["*.svg", "-i"]);
    assert!(!ok);
    assert!(stderr.contains("No files match *.svg"), "{stderr}");

    // Two files with the same name.
    fs::write(dir.0.join("a.svg"), INPUT).unwrap();
    let (ok, _, stderr) = dir.run(&["a.svg", "icons", "-o", "both"]);
    assert!(!ok);
    assert!(stderr.contains("would both be written to"), "{stderr}");
    assert!(!dir.exists("both"));
}

#[test]
fn in_place_check_and_dry_run() {
    let dir = Dir::new(
        "in_place",
        &[
            ("a.svg", INPUT),
            ("b.svg", &format!("{OPTIMIZED}\n")),
            ("broken.svg", "<svg>"),
        ],
    );
    let (ok, stdout, stderr) = dir.run(&[".", "--check"]);
    assert!(!ok);
    assert!(stdout.contains("a.svg: 60 B"), "{stdout}");
    assert!(!stdout.contains("b.svg"), "{stdout}");
    assert!(
        stdout.ends_with("3 files checked, 1 not optimized, 1 failed\n"),
        "{stdout}"
    );
    assert!(stderr.contains("broken.svg: Parse error"), "{stderr}");
    assert!(dir.run(&["b.svg", "--check"]).0);

    let (ok, stdout, _) = dir.run(&["a.svg", "--dry-run", "--in-place"]);
    assert!(ok);
    assert!(stdout.contains("(dry run)"), "{stdout}");
    assert_eq!(dir.read("a.svg"), INPUT);

    // A broken file does not keep the others from being optimized.
    let (ok, stdout, _) = dir.run(&["-i", "-q", "a.svg", "b.svg", "broken.svg"]);
    assert!(!ok);
    assert_eq!(stdout, "");
    assert_eq!(dir.read("a.svg"), OPTIMIZED);
    assert_eq!(dir.read("b.svg"), format!("{OPTIMIZED}\n"));
    assert_eq!(dir.read("broken.svg"), "<svg>");
    assert!(dir.run(&["a.svg", "b.svg", "--check"]).0);
    assert!(!dir.run(&["a.svg", "-i", "-o", "c.svg"]).0);
}

#[test]
fn configuration_files() {
    let dir = Dir::new(
        "configuration",
        &[
            (
                "svgtidy.config.json",
                r#"{"disable":["removeTitle"],"precision":1}"#,
            ),
            ("other.json", r#"{"plugins":[]}"#),
            ("wrong.json", r#"{"precison":1}"#),
            ("sub/a.svg", INPUT),
        ],
    );
    let run = |args: &[&str]| {
        let (ok, stdout, stderr) = dir.run(&[&["sub/a.svg"], args].concat());
        assert!(ok, "{stderr}");
        stdout.trim_end().to_string()
    };
    let title = "<title>a</title>";
    assert_eq!(
        run(&[]),
        format!(r#"<svg>{title}<path d="M0 0h9.1v9H0z"/></svg>"#)
    );
    assert_eq!(run(&["--no-config"]), OPTIMIZED);
    assert_eq!(run(&["--config", "other.json"]), INPUT);
    // The command line wins.
    assert_eq!(
        run(&["--enable", "removeTitle", "-p", "0"]),
        r#"<svg><path d="M0 0h9v9H0z"/></svg>"#
    );
    assert_eq!(
        run(&["--preset", "safe", "-p", "2"]),
        format!(r#"<svg>{title}<rect height="9" width="9.12"/></svg>"#)
    );

    let (ok, _, stderr) = dir.run(&["sub/a.svg", "--config", "wrong.json"]);
    assert!(!ok);
    assert_eq!(stderr, "Error: wrong.json: unknown option: precison\n");
}
