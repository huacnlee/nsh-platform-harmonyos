//! Device tests use NSH's public runner and agent, with hdc as the native driver.

mod device;
mod host;
mod native;
mod report;

use anyhow::{Context, bail};
use nsh_testing::{BailCounter, HostTarget, Platform, TestRun};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs,
    io::{self, IsTerminal as _, Read},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use crate::paths::join_all;

pub(crate) const UINPUT_DISPLAY_ENV: &str = "NSH_HARMONYOS_UINPUT_DISPLAY";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UinputDisplayMode {
    /// Omit `-D` on single-display devices; on multi-display devices, pass `-D <displayId>`
    /// when `uinput` supports it and fail loudly if a secondary display requires `-D` on an
    /// older `uinput`.
    #[default]
    Auto,
    /// Always pass `-D <displayId>` to `uinput`.
    Always,
    /// Never pass `-D <displayId>` to `uinput`.
    Never,
}

impl UinputDisplayMode {
    pub(crate) fn parse(raw: &str) -> anyhow::Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "always" => Ok(Self::Always),
            "never" => Ok(Self::Never),
            other => bail!("--uinput-display is auto, always or never, not {other:?}"),
        }
    }
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Options {
    pub(crate) extra_paths: Vec<PathBuf>,
    pub(crate) filters: Vec<String>,
    pub(crate) bail: Option<usize>,
    pub(crate) retry: u32,
    pub(crate) trace: bool,
    pub(crate) junit: Option<PathBuf>,
    pub(crate) uinput_display: Option<UinputDisplayMode>,
}

impl Options {
    pub(crate) fn resolve_uinput_display_mode(
        &self,
        env_value: Option<&str>,
    ) -> anyhow::Result<UinputDisplayMode> {
        if let Some(mode) = self.uinput_display {
            return Ok(mode);
        }
        match env_value.map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw) => UinputDisplayMode::parse(raw)
                .with_context(|| format!("invalid {UINPUT_DISPLAY_ENV} value {raw:?}")),
            None => Ok(UinputDisplayMode::Auto),
        }
    }
}

pub(crate) struct Runner<'a> {
    options: &'a crate::Options,
    plan: Plan,
}

impl<'a> Runner<'a> {
    pub(crate) fn new(options: &'a crate::Options) -> anyhow::Result<Self> {
        if !options.hap {
            bail!("test requires a HAP; --no-hap is for package");
        }
        if options.out.is_some() {
            bail!("--out is for package; test artifacts are under .nsh/harmonyos/test");
        }
        let plan = Plan::read(&options.test_paths())?;
        Ok(Self { options, plan })
    }

    pub(crate) fn run(self) -> anyhow::Result<()> {
        crate::output_dir::ensure_no_symlinks(&self.plan.app, Path::new(".nsh/harmonyos/test"))?;
        crate::output_dir::ensure_no_symlinks(&self.plan.app, Path::new(".nsh/harmonyos/project"))?;
        if !self.plan.others.is_empty() {
            eprintln!("{}", others_line(&self.plan.others));
        }
        fs::create_dir_all(&self.plan.work)?;
        let app_lock = fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.plan.work.join("run.lock"))?;
        app_lock
            .try_lock()
            .context("another device test is already running for this app")?;
        let cancelled = Arc::new(AtomicBool::new(false));
        let signal = cancelled.clone();
        ctrlc::set_handler(move || {
            signal.store(true, Ordering::Release);
        })?;
        let deveco = crate::sdk::DevEco::find()
            .context("test needs DevEco Studio or hvigor to build a HAP")?;
        let hdc = deveco
            .hdc()
            .context("hdc was not found in PATH or the SDK")?;
        let env_uinput_display = std::env::var(UINPUT_DISPLAY_ENV).ok();
        let uinput_display_mode = self
            .options
            .test
            .resolve_uinput_display_mode(env_uinput_display.as_deref())?;
        let device = device::Device::discover(
            hdc,
            self.options.device.as_deref(),
            self.plan.work.join("artifacts"),
            cancelled.clone(),
            uinput_display_mode,
        )?;
        let project = join_all(&self.plan.app, [".nsh", "harmonyos", "project"]);
        let release = self.options.release.unwrap_or(false);
        let arch = match self.options.arch {
            Some(arch) => arch,
            None => device
                .shell(&["param", "get", "const.product.cpu.abilist"])
                .ok()
                .and_then(|out| crate::sdk::parse_device_arch(&out))
                .unwrap_or(crate::sdk::Arch::Arm64),
        };
        let config = crate::package(&self.plan.app, &project, arch, release, true, self.options)?;
        let hap = crate::hap(&deveco, &project, &config, self.options, release)?;
        if cancelled.load(Ordering::Acquire) {
            bail!("test run interrupted");
        }
        device.install(&hap.path).with_context(|| {
            if hap.signed {
                format!("installing test host {}", config.id)
            } else {
                format!(
                    "installing unsigned test host: if this device requires signing, open {} in DevEco Studio and configure signing for test bundle {}",
                    project.display(), config.id
                )
            }
        })?;
        let desktop = device.is_desktop();
        let hosts = host::Hosts::new(
            device,
            config.id,
            self.plan.work.clone(),
            self.plan.app.clone(),
            crate::is_rust_app(&self.plan.app),
            self.options.verbose,
        );
        let sets = vec![nsh_base::registry()];
        let mut target = HostTarget::default();
        target.name = "harmonyos".into();
        target.platform = if desktop {
            Platform::Linux
        } else {
            Platform::Android
        };
        target.sized = desktop;
        let run = TestRun {
            ui_sets: sets.clone(),
            compile: nsh_testing::compiler(sets),
            work_dir: self.plan.work.join("files"),
            filters: self.options.test.filters.clone(),
            only_tests: None,
            bail: self.options.test.bail,
            retry: self.options.test.retry,
            trace: self
                .options
                .test
                .trace
                .then(|| Arc::new(Mutex::new(Box::new(io::stdout()) as _))),
            host: Some(hosts.starter()),
            target: Some(target),
            page_host: None,
        };
        let start = Instant::now();
        let mut report = report::Report::default();
        let failures = run.bail.map(|limit| BailCounter::new(limit, 0));
        for file in &self.plan.files {
            if failures.as_ref().is_some_and(BailCounter::is_reached) {
                break;
            }
            let _ = fs::remove_file(join_all(&self.plan.work, ["artifacts", "last.png"]));
            if cancelled.load(Ordering::Acquire) {
                report.error(file, "test run interrupted");
                break;
            }
            let mut record =
                |result: &nsh_testing::TestResult| report.record(file, result, &self.plan.work);
            let outcome = match &failures {
                Some(counter) => counter.run_file(&run, file, &mut record),
                None => nsh_testing::run_file(&run, file, &mut record),
            };
            if let Err(error) = outcome {
                if let Some(counter) = &failures {
                    counter.record_failure();
                }
                report.error(file, &error);
            }
        }
        if let Err(error) = hosts.finish() {
            report.error(&self.plan.app, &format!("test cleanup: {error:#}"));
        }
        if let Some(path) = &self.options.test.junit {
            report.write(path, start.elapsed())?;
        }
        report.finish(start.elapsed())
    }
}

#[derive(Debug)]
struct Plan {
    app: PathBuf,
    work: PathBuf,
    files: Vec<PathBuf>,
    others: BTreeMap<PathBuf, &'static str>,
}

impl Plan {
    fn read(given: &[PathBuf]) -> anyhow::Result<Self> {
        if given.is_empty() {
            bail!("at least one path is required");
        }
        let mut canonical_paths = Vec::with_capacity(given.len());
        let mut shared_app: Option<PathBuf> = None;
        for raw in given {
            let path = raw
                .canonicalize()
                .with_context(|| format!("no test input {}", raw.display()))?;
            if given.len() > 1 && !path.is_dir() && !is_test(&path) {
                bail!(
                    "{}: cannot mix an app entry with multiple paths; pass test files or directories, or a single app entry",
                    raw.display()
                );
            }
            let directory = if path.is_dir() {
                path.as_path()
            } else {
                path.parent().context("test file has no parent")?
            };
            let app = directory
                .ancestors()
                .find(|dir| dir.join("nsh.json").is_file())
                .context("test input is not inside an NSH app (no nsh.json)")?
                .to_path_buf();
            match &shared_app {
                Some(first_app) if first_app != &app => {
                    bail!(
                        "all paths passed to `nsh test` must belong to the same app ({} vs {})",
                        first_app.display(),
                        app.display()
                    );
                }
                None => shared_app = Some(app),
                Some(_) => {}
            }
            canonical_paths.push(path);
        }
        let app = shared_app.expect("non-empty paths");
        let work = join_all(&app, [".nsh", "harmonyos", "test"]);
        let mut files = Vec::new();
        let mut seen = HashSet::new();
        let mut others = BTreeMap::new();
        let runners = other_runners(&app);

        if canonical_paths.len() == 1
            && !canonical_paths[0].is_dir()
            && !is_test(&canonical_paths[0])
        {
            crate::output_dir::ensure_no_symlinks(&app, Path::new(".nsh/harmonyos/test"))?;
            let path = &canonical_paths[0];
            let mut steps = String::new();
            let stdin = io::stdin();
            if !stdin.is_terminal() {
                stdin.lock().read_to_string(&mut steps)?;
            }
            let files_dir = work.join("files");
            fs::create_dir_all(&files_dir)?;
            let file = files_dir.join(format!("steps-{}.test.ts", std::process::id()));
            let entry =
                serde_json::to_string(path.to_str().context("test entry path must be UTF-8")?)?;
            fs::write(
                &file,
                format!(
                    "import {{ test, open, expect }} from 'nsh/test';\ntest('steps', async () => {{\nconst app = await open({entry}, {{ network: 'live' }});\nawait app.wait(500);\n{steps}\n}});\n"
                ),
            )?;
            files.push(file);
        } else {
            for path in &canonical_paths {
                if path.is_dir() {
                    let mut dir_files = Vec::new();
                    Self::discover(&test_root(path), &runners, &mut dir_files, &mut others);
                    dir_files.sort();
                    for file in dir_files {
                        if seen.insert(file.clone()) {
                            files.push(file);
                        }
                    }
                } else if is_test(path) && seen.insert(path.clone()) {
                    files.push(path.clone());
                }
            }
            // Explicitly named files always run, whatever runner they import.
            others.retain(|file, _| !seen.contains(file));
        }
        if files.is_empty() {
            if !others.is_empty() {
                bail!(
                    "no NSH test files in {} ({})",
                    canonical_paths[0].display(),
                    others_line(&others)
                );
            }
            bail!(
                "no *.test.tsx or *.test.ts files in {}",
                canonical_paths[0].display()
            );
        }
        Ok(Self {
            app,
            work,
            files,
            others,
        })
    }

    fn discover(
        directory: &Path,
        runners: &[&'static str],
        out: &mut Vec<PathBuf>,
        others: &mut BTreeMap<PathBuf, &'static str>,
    ) {
        let walk = ignore::WalkBuilder::new(directory)
            .standard_filters(false)
            .git_ignore(true)
            .git_exclude(true)
            .git_global(true)
            .parents(true)
            .follow_links(true)
            .filter_entry(|entry| {
                let name = entry.file_name().to_string_lossy();
                entry.depth() == 0
                    || !entry.file_type().is_some_and(|t| t.is_dir())
                    || (!name.starts_with('.')
                        && name != "node_modules"
                        && name != "oh_modules"
                        && name != "target")
            })
            .build();
        for entry in walk.flatten() {
            let path = entry.path();
            if path.is_file() && is_test(path) {
                let runner = fs::read_to_string(path)
                    .ok()
                    .and_then(|text| other_runner(&text, runners));
                let file = entry.into_path();
                match runner {
                    Some(runner) => {
                        others.insert(file, runner);
                    }
                    None => out.push(file),
                }
            }
        }
    }
}

/// Where the test files of `path` live: the directory of `nsh.json`'s `"entry"`
/// (for example `"entry": "app/App.tsx"` -> `app/`), or `path` itself.
fn test_root(path: &Path) -> PathBuf {
    match nsh_bundler::app_dir::config_entry(path) {
        Ok(Some(entry)) => entry
            .parent()
            .map_or_else(|| path.to_owned(), Path::to_path_buf),
        _ => path.to_owned(),
    }
}

fn other_runners(app_dir: &Path) -> Vec<&'static str> {
    let config = fs::read_to_string(app_dir.join("nsh.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .unwrap_or_default();
    let mut runners = vec![
        "bun:test",
        "node:test",
        "vitest",
        "@jest/globals",
        "@playwright/test",
    ];
    runners.retain(|module| config["resolve"]["alias"][module].is_null());
    runners
}

fn other_runner(text: &str, runners: &[&'static str]) -> Option<&'static str> {
    if imports(text, "nsh/test") {
        return None;
    }
    runners.iter().copied().find(|module| imports(text, module))
}

fn imports(text: &str, module: &str) -> bool {
    ['"', '\''].iter().any(|quote| {
        text.match_indices(&format!("{quote}{module}{quote}"))
            .any(|(at, _)| {
                let before = text[..at].trim_end();
                let names = before.rmatch_indices("import").find_map(|(start, word)| {
                    let line = before[..start].rsplit('\n').next().unwrap_or_default();
                    line.trim()
                        .is_empty()
                        .then(|| before[start + word.len()..].trim_start())
                });
                names.is_some_and(|names| {
                    (names.is_empty() || names.ends_with("from"))
                        && !names.starts_with("type ")
                        && !names.contains(['"', '\''])
                })
            })
    })
}

fn others_line(others: &BTreeMap<PathBuf, &'static str>) -> String {
    let runners = others.values().copied().collect::<BTreeSet<_>>();
    let runners = runners.into_iter().collect::<Vec<_>>().join(", ");
    let count = others.len();
    let files = if count == 1 { "file" } else { "files" };
    format!("left out {count} test {files} written for another runner ({runners})")
}

fn is_test(path: &Path) -> bool {
    path.file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.ends_with(".test.tsx") || s.ends_with(".test.ts"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_test_files_resolve_their_app_and_generated_files_are_skipped() {
        let root =
            std::env::temp_dir().join(format!("nsh-harmonyos-discovery-{}", std::process::id()));
        fs::create_dir_all(root.join("tests")).unwrap();
        fs::create_dir_all(root.join(".nsh")).unwrap();
        fs::write(root.join("nsh.json"), "{}").unwrap();
        let test_file = join_all(&root, ["tests", "a.test.tsx"]);
        fs::write(&test_file, "").unwrap();
        fs::write(join_all(&root, [".nsh", "old.test.tsx"]), "").unwrap();
        let plan = Plan::read(std::slice::from_ref(&root)).unwrap();
        assert_eq!(plan.files, [test_file.canonicalize().unwrap()]);
        assert_eq!(
            Plan::read(std::slice::from_ref(&test_file)).unwrap().app,
            root.canonicalize().unwrap()
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn multi_path_discovery_preserves_order_dedups_honors_gitignore_and_filters_other_runners() {
        let root = std::env::temp_dir().join(format!(
            "nsh-harmonyos-multi-discovery-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let app = root.join("app-one");
        let other_app = root.join("app-two");
        fs::create_dir_all(app.join(".git")).unwrap();
        fs::create_dir_all(app.join("ui/ignored")).unwrap();
        fs::create_dir_all(app.join("server")).unwrap();
        fs::create_dir_all(&other_app).unwrap();
        fs::write(app.join(".gitignore"), "ui/ignored/\n").unwrap();
        fs::write(app.join("nsh.json"), r#"{"entry":"ui/App.tsx"}"#).unwrap();
        fs::write(app.join("ui/App.tsx"), "export default function App() {}").unwrap();
        let test_a = app.join("ui/a.test.tsx");
        let test_b = app.join("ui/b.test.tsx");
        let test_vitest = app.join("ui/unit.test.ts");
        let test_ignored = app.join("ui/ignored/skip.test.tsx");
        let server_test = app.join("server/api.test.ts");
        fs::write(&test_a, "import { test } from 'nsh/test';\n").unwrap();
        fs::write(&test_b, "import { test } from 'nsh/test';\n").unwrap();
        fs::write(&test_vitest, "import { describe, test } from 'vitest';\n").unwrap();
        fs::write(&test_ignored, "import { test } from 'nsh/test';\n").unwrap();
        fs::write(&server_test, "import { test } from 'nsh/test';\n").unwrap();

        fs::write(other_app.join("nsh.json"), "{}").unwrap();
        let other_test = other_app.join("other.test.tsx");
        fs::write(&other_test, "import { test } from 'nsh/test';\n").unwrap();

        // Directory discovery respects `entry` test_root (`ui/`), `.gitignore`, and skips vitest.
        let dir_plan = Plan::read(std::slice::from_ref(&app)).unwrap();
        assert_eq!(
            dir_plan.files,
            vec![
                test_a.canonicalize().unwrap(),
                test_b.canonicalize().unwrap()
            ]
        );
        assert_eq!(dir_plan.others.len(), 1);
        assert_eq!(
            others_line(&dir_plan.others),
            "left out 1 test file written for another runner (vitest)"
        );

        // Multiple explicit paths preserve order, deduplicate, and allow explicitly named foreign files.
        let ordered = Plan::read(&[
            test_b.clone(),
            test_a.clone(),
            test_b.clone(),
            test_vitest.clone(),
        ])
        .unwrap();
        assert_eq!(
            ordered.files,
            vec![
                test_b.canonicalize().unwrap(),
                test_a.canonicalize().unwrap(),
                test_vitest.canonicalize().unwrap(),
            ]
        );
        assert!(ordered.others.is_empty());

        // Resolving alias in `nsh.json` lets vitest-importing files be discovered automatically.
        fs::write(
            app.join("nsh.json"),
            r#"{"entry":"ui/App.tsx","resolve":{"alias":{"vitest":"./shim.ts"}}}"#,
        )
        .unwrap();
        let aliased = Plan::read(std::slice::from_ref(&app)).unwrap();
        assert_eq!(aliased.files.len(), 3);
        assert!(aliased.others.is_empty());

        // Cross-app paths are rejected.
        let err = Plan::read(&[test_a, other_test]).unwrap_err();
        assert!(
            err.to_string().contains("must belong to the same app"),
            "{err}"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn uinput_display_mode_prefers_cli_over_env_and_validates_values() {
        let mut opts = Options::default();
        assert_eq!(
            opts.resolve_uinput_display_mode(None).unwrap(),
            UinputDisplayMode::Auto
        );
        assert_eq!(
            opts.resolve_uinput_display_mode(Some("   ")).unwrap(),
            UinputDisplayMode::Auto
        );
        assert_eq!(
            opts.resolve_uinput_display_mode(Some("never")).unwrap(),
            UinputDisplayMode::Never
        );
        assert_eq!(
            opts.resolve_uinput_display_mode(Some("ALWAYS")).unwrap(),
            UinputDisplayMode::Always
        );
        assert!(opts.resolve_uinput_display_mode(Some("invalid")).is_err());

        opts.uinput_display = Some(UinputDisplayMode::Always);
        assert_eq!(
            opts.resolve_uinput_display_mode(Some("never")).unwrap(),
            UinputDisplayMode::Always
        );
        assert_eq!(
            opts.resolve_uinput_display_mode(Some("invalid")).unwrap(),
            UinputDisplayMode::Always
        );
    }
}
