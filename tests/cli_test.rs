//! Runs the command line program.
//!
//! With `SVGTIDY_CLI=pkg/cli.js` these tests run the command of the npm package instead, which has to
//! do the same.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const INPUT: &str = r#"<svg><title>a</title><rect width="9.1234" height="9"/></svg>"#;
const OPTIMIZED: &str = r#"<svg><path d="M0 0h9.123v9H0z"/></svg>"#;

fn command() -> Command {
    match std::env::var_os("SVGTIDY_CLI") {
        Some(script) => {
            let mut node = Command::new("node");
            node.arg(Path::new(env!("CARGO_MANIFEST_DIR")).join(script));
            node
        }
        None => Command::new(env!("CARGO_BIN_EXE_svgtidy")),
    }
}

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
        let mut child = command()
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

#[test]
fn help_and_version() {
    let dir = Dir::new("help", &[]);
    let (ok, help, _) = dir.run(&["--help"]);
    assert!(ok);
    let program = Command::new(env!("CARGO_BIN_EXE_svgtidy"))
        .arg("--help")
        .output()
        .unwrap();
    assert_eq!(help, String::from_utf8(program.stdout).unwrap());
    let (ok, version, _) = dir.run(&["--version"]);
    assert!(ok);
    assert_eq!(version, format!("svgtidy {}\n", env!("CARGO_PKG_VERSION")));
}

#[test]
fn arguments() {
    let dir = Dir::new("arguments", &[("a.svg", INPUT), ("-b.svg", INPUT)]);
    for args in [
        &["a.svg", "-p2"][..],
        &["-p", "2", "a.svg"],
        &["-p=2", "a.svg"],
        &["--precision=2", "a.svg"],
        &["-p2", "--", "-b.svg"],
    ] {
        let (ok, stdout, stderr) = dir.run(args);
        assert!(ok, "{args:?}: {stderr}");
        assert!(stdout.contains("h9.12v9"), "{args:?}: {stdout}");
    }
    let lists = ["a.svg", "--disable", "removeTitle,convertShapeToPath"];
    let (_, stdout, _) = dir.run(&[&lists[..], &["--disable=sortAttrs", "-q"]].concat());
    assert_eq!(
        stdout,
        "<svg><title>a</title><rect width=\"9.123\" height=\"9\"/></svg>\n"
    );

    for (args, expected) in [
        (&["a.svg", "--foo"][..], "unexpected argument '--foo'"),
        (&[], "required arguments were not provided"),
        (&["a.svg", "-i", "-o", "b"], "'--in-place' cannot be used"),
        (
            &["a.svg", "--check", "--dry-run"],
            "'--check' cannot be used",
        ),
        (&["a.svg", "-p", "256"], "invalid value '256'"),
        (&["a.svg", "-p"], "a value is required for '--precision"),
        (&["a.svg", "-q", "-q"], "cannot be used multiple times"),
        (&["a.svg", "--quiet=1"], "unexpected value '1'"),
    ] {
        let (ok, stdout, stderr) = dir.run(args);
        assert!(!ok && stdout.is_empty(), "{args:?}");
        assert!(stderr.contains(expected), "{args:?}: {stderr}");
    }
}

#[test]
fn parameters_of_plugins() {
    let svg = r#"<svg><g id="a" class="b"><path fill="red" d="M0 0h9v9z"/></g><path id="c" d="M9 9h9v9z"/></svg>"#;
    let config = r#"{"addAttributesToSVGElement":{"role":"none"}}"#;
    let files = [("a.svg", svg), ("svgtidy.config.json", config)];
    let dir = Dir::new("parameters", &files);
    let (ok, stdout, stderr) = dir.run(&[
        "a.svg",
        "--disable=cleanupIds",
        "--prefix-ids=x-",
        "--remove-attrs=path:fill",
        "--remove-elements=#c",
        "--add-attribute=role=img",
        "--add-attribute",
        "title=a,b",
        "--add-class=i,j",
    ]);
    assert!(ok, "{stderr}");
    assert_eq!(
        stdout,
        "<svg role=\"img\" title=\"a,b\" class=\"i j\"><g class=\"x-b\" id=\"x-a\"><path d=\"M0 0h9v9z\"/></g></svg>\n"
    );
    for (arg, expected) in [
        (
            "--remove-elements=c",
            "--remove-elements needs #id or .class, not \"c\"",
        ),
        (
            "--add-attribute=a",
            "--add-attribute needs NAME=VALUE, not \"a\"",
        ),
        ("--enable=foo", "Unknown plugin(s): foo"),
        (
            "--preset=foo",
            "unknown preset: foo (there are safe, default, aggressive)",
        ),
    ] {
        let (ok, _, stderr) = dir.run(&["a.svg", arg]);
        assert!(!ok);
        assert_eq!(stderr, format!("Error: {expected}\n"));
    }
}

#[test]
fn patterns() {
    let names = [
        "a1.svg",
        "b2.svg",
        "x/a1.svg",
        "x/y/c[1].svg",
        "x/y/.d.svg",
        "x/y/e.txt",
    ];
    let dir = Dir::new("patterns", &names.map(|name| (name, INPUT)));
    let find = |patterns: &[&str]| -> Vec<String> {
        let (ok, stdout, stderr) = dir.run(&[patterns, &["--dry-run"]].concat());
        assert!(ok, "{stderr}");
        let files = stdout.lines().filter_map(|line| line.split_once(": "));
        let files = files.map(|(file, _)| file.replace('\\', "/"));
        files.filter(|file| !file.contains("(dry run)")).collect()
    };
    let all = ["a1.svg", "b2.svg", "x/a1.svg", "x/y/.d.svg", "x/y/c[1].svg"];
    assert_eq!(find(&["**/*.svg"]), all);
    assert_eq!(find(&["**/**/*.svg", "a1.svg", "x"]), all);
    assert_eq!(find(&["[a-b]?.svg"]), all[..2]);
    assert_eq!(find(&["[!a]?.svg"]), ["b2.svg"]);
    assert_eq!(find(&["*/a1.svg"]), ["x/a1.svg"]);
    assert_eq!(find(&["x/**/*.txt"]), ["x/y/e.txt"]);
    assert_eq!(find(&["./x/./*.svg", "x/a1.svg"]), ["x/a1.svg"]);
    assert!(dir.run(&["./x/*.svg", "-o", "out"]).0);
    assert!(dir.exists("out/a1.svg"));
    assert_eq!(find(&["x/y/c[1].svg"]), ["x/y/c[1].svg"]);
    assert_eq!(find(&["x/y/c[[]1].*"]), ["x/y/c[1].svg"]);
    for pattern in ["a**", "[a"] {
        let (ok, _, stderr) = dir.run(&[pattern, "--check"]);
        assert!(!ok);
        assert!(
            stderr.starts_with(&format!("Error: {pattern}: ")),
            "{stderr}"
        );
    }
}

#[test]
fn encodings() {
    let dir = Dir::new("encodings", &[("bom.svg", &format!("\u{feff}{INPUT}"))]);
    let (ok, stdout, _) = dir.run(&["bom.svg", "--dry-run"]);
    assert!(ok);
    assert!(stdout.starts_with("bom.svg: 63 B -> 38 B"), "{stdout}");
    fs::write(dir.0.join("latin.svg"), b"<svg><title>\xe9</title></svg>").unwrap();
    let (ok, _, stderr) = dir.run(&["latin.svg"]);
    assert!(!ok);
    assert!(stderr.contains("valid UTF-8"), "{stderr}");
}
