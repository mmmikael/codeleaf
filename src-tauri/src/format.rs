//! Code formatting for languages Prettier doesn't cover, using the formatter
//! that is standard for the language if it's installed (rustfmt, gofmt, …).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(10);

/// How the document is indented, as shown in the status bar.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
pub struct Indent {
    tabs: bool,
    size: u8,
}

struct Tool {
    program: &'static str,
    args: Vec<String>,
}

fn tool(program: &'static str, args: &[&str]) -> Tool {
    Tool {
        program,
        args: args.iter().map(|a| a.to_string()).collect(),
    }
}

/// The formatters to try for a language, best first. All read stdin and write
/// stdout. The file name lets them find the project's own configuration.
fn tools(language: &str, name: &str, dir: Option<&Path>, indent: Indent) -> Vec<Tool> {
    match language {
        "Rust" => {
            let edition = dir.and_then(cargo_edition).unwrap_or("2021".into());
            vec![tool(
                "rustfmt",
                &["--emit", "stdout", "--edition", &edition],
            )]
        }
        "Go" => vec![tool("gofmt", &[])],
        "Python" => vec![
            tool("ruff", &["format", "--stdin-filename", name, "-"]),
            tool("black", &["--quiet", "--stdin-filename", name, "-"]),
        ],
        "Shell" => {
            // shfmt uses tabs unless told otherwise, and ignores .editorconfig
            // as soon as it is told.
            let configured =
                dir.is_some_and(|d| d.ancestors().any(|d| d.join(".editorconfig").is_file()));
            let width = if indent.tabs { 0 } else { indent.size }.to_string();
            let mut args = vec!["-filename", name];
            if !configured {
                args.extend(["-i", &width]);
            }
            args.push("-");
            vec![tool("shfmt", &args)]
        }
        "C" | "C++" | "Objective-C" | "Objective-C++" | "Java" | "C#" | "ProtoBuf" => {
            vec![tool("clang-format", &["--assume-filename", name])]
        }
        "Swift" => vec![
            tool("swift-format", &["format", "--assume-filename", name, "-"]),
            tool(
                "xcrun",
                &["swift-format", "format", "--assume-filename", name, "-"],
            ),
        ],
        _ => vec![],
    }
}

/// The edition from the nearest Cargo.toml that names one.
fn cargo_edition(dir: &Path) -> Option<String> {
    dir.ancestors().find_map(|d| {
        let manifest = std::fs::read_to_string(d.join("Cargo.toml")).ok()?;
        manifest.lines().find_map(|line| {
            let value = line
                .trim()
                .strip_prefix("edition")?
                .trim_start()
                .strip_prefix('=')?;
            let year = value.split('"').nth(1)?;
            (year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit())).then(|| year.into())
        })
    })
}

/// Apps started from Finder get a minimal PATH, so look in the usual places too.
fn find_program(name: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let from_home = [".cargo/bin", ".local/bin", "go/bin"]
        .iter()
        .filter_map(|dir| home.as_ref().map(|h| h.join(dir)));
    let fixed = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/local/go/bin"].map(PathBuf::from);
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        // A relative entry could run a program from the document's own folder.
        .filter(|dir| dir.is_absolute())
        .chain(from_home)
        .chain(fixed)
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}

/// Formats `content`; nothing if there is no formatter for the language.
#[tauri::command(async)]
pub fn format_native(
    language: String,
    path: Option<PathBuf>,
    content: String,
    indent: Indent,
) -> Result<Option<String>, String> {
    let dir = path.as_deref().and_then(Path::parent);
    let name = path
        .as_deref()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| default_name(&language).into());
    let tools = tools(&language, &name, dir, indent);
    if tools.is_empty() {
        return Ok(None);
    }
    for tool in &tools {
        if let Some(program) = find_program(tool.program) {
            return run(&program, tool, dir, content).map(Some);
        }
    }
    let names: Vec<_> = tools.iter().map(|t| t.program).collect();
    Err(format!(
        "To format {language}, install {}.",
        names.join(" or ")
    ))
}

/// What to call an unsaved file; formatters pick the dialect by extension.
fn default_name(language: &str) -> &'static str {
    match language {
        "C" => "untitled.c",
        "C++" => "untitled.cpp",
        "Objective-C" => "untitled.m",
        "Objective-C++" => "untitled.mm",
        "Java" => "Untitled.java",
        "C#" => "Untitled.cs",
        "ProtoBuf" => "untitled.proto",
        "Python" => "untitled.py",
        "Swift" => "untitled.swift",
        "Shell" => "untitled.sh",
        _ => "untitled",
    }
}

fn run(program: &Path, tool: &Tool, dir: Option<&Path>, content: String) -> Result<String, String> {
    let fail = |e: std::io::Error| format!("Couldn’t run {}: {e}", tool.program);
    let mut command = Command::new(program);
    command
        .args(&tool.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = dir.filter(|d| d.is_dir()) {
        command.current_dir(dir);
    }
    let mut child = command.spawn().map_err(fail)?;

    // Separate threads, so a full pipe on one side can't block the other.
    let mut stdin = child.stdin.take().expect("stdin is piped");
    std::thread::spawn(move || {
        let _ = stdin.write_all(content.as_bytes());
    });
    let stdout = read_all(child.stdout.take().expect("stdout is piped"));
    let stderr = read_all(child.stderr.take().expect("stderr is piped"));

    let deadline = Instant::now() + TIMEOUT;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(fail)? {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{} took too long.", tool.program));
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let stdout = stdout.join().unwrap_or_default();
    if status.success() {
        return String::from_utf8(stdout)
            .map_err(|_| format!("{} returned invalid text.", tool.program));
    }
    let stderr = stderr.join().unwrap_or_default();
    let stderr = String::from_utf8_lossy(&stderr);
    let reason = stderr.lines().find(|l| !l.trim().is_empty());
    Err(format!(
        "{}: {}",
        tool.program,
        reason.unwrap_or("couldn’t format this file").trim()
    ))
}

fn read_all(mut source: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = source.read_to_end(&mut bytes);
        bytes
    })
}

#[derive(Debug, serde::Serialize)]
pub struct PrettierConfig {
    path: PathBuf,
    text: String,
}

/// The nearest Prettier configuration file for a document, unparsed. Only data
/// files count: a `prettier.config.js` would mean running the project's code.
#[tauri::command(async)]
pub fn prettier_config(path: PathBuf) -> Option<PrettierConfig> {
    path.parent()?.ancestors().find_map(|dir| {
        [".prettierrc", ".prettierrc.json", "package.json"]
            .iter()
            .find_map(|name| {
                let path = dir.join(name);
                let text = std::fs::read_to_string(&path).ok()?;
                if *name == "package.json" {
                    let package: serde_json::Value = serde_json::from_str(&text).ok()?;
                    let config = package.get("prettier").filter(|c| c.is_object())?;
                    return Some(PrettierConfig {
                        path,
                        text: config.to_string(),
                    });
                }
                Some(PrettierConfig { path, text })
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPACES: Indent = Indent {
        tabs: false,
        size: 2,
    };

    #[test]
    fn shfmt_keeps_the_indentation_unless_the_project_sets_it() {
        let base = std::env::temp_dir().join(format!("codeleaf-shfmt-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let args = |indent| {
            tools("Shell", "a.sh", Some(&base), indent)[0]
                .args
                .join(" ")
        };
        assert_eq!(args(SPACES), "-filename a.sh -i 2 -");
        let tabs = Indent {
            tabs: true,
            size: 4,
        };
        assert_eq!(args(tabs), "-filename a.sh -i 0 -");
        std::fs::write(base.join(".editorconfig"), "root = true\n").unwrap();
        assert_eq!(args(SPACES), "-filename a.sh -");
        std::fs::remove_dir_all(&base).unwrap();

        if find_program("shfmt").is_some() {
            let code = "if a; then\nb\nfi\n".to_string();
            assert_eq!(
                format_native("Shell".into(), None, code, SPACES),
                Ok(Some("if a; then\n  b\nfi\n".into()))
            );
        }
    }

    #[test]
    fn unknown_languages_have_no_formatter() {
        assert_eq!(
            format_native("Brainf*ck".into(), None, "+".into(), SPACES),
            Ok(None)
        );
    }

    #[test]
    fn rustfmt_formats_and_reports_syntax_errors() {
        if find_program("rustfmt").is_none() {
            return;
        }
        let format = |code: &str| format_native("Rust".into(), None, code.into(), SPACES);
        assert_eq!(
            format("fn  a( ){}").unwrap().as_deref(),
            Some("fn a() {}\n")
        );
        assert!(format("fn a( {").unwrap_err().starts_with("rustfmt: "));
    }

    #[test]
    fn finds_edition_and_prettier_config_in_parent_folders() {
        let base = std::env::temp_dir().join(format!("codeleaf-config-{}", std::process::id()));
        let src = base.join("src/deep");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(base.join("Cargo.toml"), "[package]\nedition = \"2024\"\n").unwrap();
        std::fs::write(base.join("src/package.json"), r#"{"name":"x"}"#).unwrap();
        std::fs::write(base.join("package.json"), r#"{"prettier":{"semi":false}}"#).unwrap();
        assert_eq!(cargo_edition(&src).as_deref(), Some("2024"));
        let config = prettier_config(src.join("a.ts")).unwrap();
        assert_eq!(config.text, r#"{"semi":false}"#);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
