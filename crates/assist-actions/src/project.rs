//! "build the project", "run the tests", "lint the project" (PLAN.md Phase 8): finds what
//! kind of project the job's folder holds and runs its own build, test or lint command. A
//! justfile's recipes come first, then Cargo, npm scripts, Go, Make and Python. The command
//! comes from the project's files and runs code from them, so it counts as `shell`: it asks
//! first, and is refused by voice.

use std::path::Path;
use std::sync::Arc;

use assist_core::action::{
    Action, ActionError, BoxFuture, Chunk, Input, JobCtx, Lane, Manifest, Output, PipeShape,
};
use assist_core::policy::Capability;

use crate::process;

/// Longest project file read to find its recipes or scripts.
const MAX_FILE: u64 = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Task {
    Build,
    Test,
    Lint,
}

const fn manifest(name: &'static str) -> Manifest {
    Manifest {
        name,
        capabilities: &[Capability::Shell],
        owner_defined: false,
        lane: Lane::Background,
        pipe: PipeShape::SOURCE,
    }
}

static BUILD: Manifest = manifest("build_project");
static TEST: Manifest = manifest("test_project");
static LINT: Manifest = manifest("lint_project");

/// Build, test and lint.
pub fn all() -> Vec<Arc<dyn Action>> {
    [Task::Build, Task::Test, Task::Lint]
        .into_iter()
        .map(|task| Arc::new(Project(task)) as Arc<dyn Action>)
        .collect()
}

struct Project(Task);

impl Action for Project {
    fn manifest(&self) -> &Manifest {
        match self.0 {
            Task::Build => &BUILD,
            Task::Test => &TEST,
            Task::Lint => &LINT,
        }
    }

    fn run(&self, ctx: JobCtx, _input: Input, out: Output) -> BoxFuture<Result<(), ActionError>> {
        let task = self.0;
        Box::pin(async move {
            let dir = ctx.cwd.clone();
            let found = tokio::task::spawn_blocking(move || command(&dir, task))
                .await
                .map_err(|e| ActionError::new(e.to_string()))?;
            let command = found.ok_or_else(|| {
                ActionError::new(format!(
                    "no {} for {}: no justfile, Cargo.toml, package.json, go.mod, Makefile or \
                     pyproject.toml with one",
                    task.word(),
                    ctx.cwd.display()
                ))
            })?;
            let _ = out
                .send(Chunk::Info(format!(
                    "Running {command} in {}.",
                    ctx.cwd.display()
                )))
                .await;
            process::run(process::shell_command(&command), &ctx.cwd, &out).await
        })
    }
}

impl Task {
    fn word(self) -> &'static str {
        match self {
            Task::Build => "build",
            Task::Test => "tests",
            Task::Lint => "lint",
        }
    }

    /// Recipe, script or target names that do this, best first.
    fn names(self) -> &'static [&'static str] {
        match self {
            Task::Build => &["build"],
            Task::Test => &["test"],
            Task::Lint => &["lint", "check"],
        }
    }
}

/// The command that does `task` for the project in `dir`, if it has one. Blocking.
fn command(dir: &Path, task: Task) -> Option<String> {
    let file = |name: &str| dir.join(name).is_file();
    let read = |name: &str| {
        let path = dir.join(name);
        let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= MAX_FILE);
        small.then(|| std::fs::read_to_string(&path).ok()).flatten()
    };
    let pick = |available: &[String]| {
        task.names()
            .iter()
            .find(|n| available.iter().any(|a| a == *n))
            .copied()
    };

    for justfile in ["justfile", "Justfile", ".justfile"] {
        if let Some(text) = read(justfile) {
            if let Some(recipe) = pick(&targets(&text)) {
                return Some(format!("just {recipe}"));
            }
        }
    }
    if file("Cargo.toml") {
        return Some(
            match task {
                Task::Build => "cargo build",
                Task::Test => "cargo test",
                Task::Lint => "cargo clippy",
            }
            .to_owned(),
        );
    }
    if let Some(text) = read("package.json") {
        let scripts: Vec<String> = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| {
                v.get("scripts")?
                    .as_object()
                    .map(|s| s.keys().cloned().collect())
            })
            .unwrap_or_default();
        if let Some(script) = pick(&scripts) {
            return Some(if script == "test" {
                "npm test".to_owned()
            } else {
                format!("npm run {script}")
            });
        }
    }
    if file("go.mod") {
        return Some(
            match task {
                Task::Build => "go build ./...",
                Task::Test => "go test ./...",
                Task::Lint => "go vet ./...",
            }
            .to_owned(),
        );
    }
    for makefile in ["Makefile", "makefile", "GNUmakefile"] {
        if let Some(text) = read(makefile) {
            if let Some(target) = pick(&targets(&text)) {
                return Some(format!("make {target}"));
            }
        }
    }
    if file("pyproject.toml") || file("setup.py") {
        return match task {
            Task::Build => None,
            Task::Test => Some("python -m pytest".to_owned()),
            Task::Lint => Some("python -m ruff check .".to_owned()),
        };
    }
    None
}

/// Names defined at the start of a line as `name:` or `name args:` (just recipes, make
/// targets).
fn targets(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| !line.starts_with([' ', '\t', '#', '.']))
        .filter_map(|line| {
            let (head, _) = line.split_once(':')?;
            let name = head.split_whitespace().next()?;
            name.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                .then(|| name.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(files: &[(&str, &str)]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "assist-project-{}-{}",
            std::process::id(),
            files.first().map_or("none", |f| f.0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, text) in files {
            std::fs::write(dir.join(name), text).unwrap();
        }
        dir
    }

    #[test]
    fn finds_each_kind_of_project() {
        let just = project(&[
            (
                "justfile",
                "# recipes\nbuild:\n    cargo build\ntest *args:\n    cargo nextest run\n",
            ),
            ("Cargo.toml", "[package]"),
        ]);
        assert_eq!(command(&just, Task::Build).as_deref(), Some("just build"));
        assert_eq!(command(&just, Task::Test).as_deref(), Some("just test"));
        // No lint recipe: Cargo's own.
        assert_eq!(command(&just, Task::Lint).as_deref(), Some("cargo clippy"));

        let npm = project(&[(
            "package.json",
            r#"{"scripts": {"test": "jest", "lint": "eslint ."}}"#,
        )]);
        assert_eq!(command(&npm, Task::Test).as_deref(), Some("npm test"));
        assert_eq!(command(&npm, Task::Lint).as_deref(), Some("npm run lint"));
        assert_eq!(command(&npm, Task::Build), None);

        let make = project(&[(
            "Makefile",
            "all: build\nbuild:\n\tcc main.c\ncheck:\n\t./check.sh\n",
        )]);
        assert_eq!(command(&make, Task::Lint).as_deref(), Some("make check"));

        let python = project(&[("pyproject.toml", "[project]")]);
        assert_eq!(
            command(&python, Task::Test).as_deref(),
            Some("python -m pytest")
        );

        let empty = project(&[]);
        assert_eq!(command(&empty, Task::Build), None);
        for dir in [just, npm, make, python, empty] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}
