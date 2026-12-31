//! Safe file writes, copies, and removals inside a HarmonyOS output directory.
//!
//! Mirrors upstream `nsh-cli/src/output_dir.rs`: the default project output
//! paths and names below any output directory come from the project checkout,
//! which may be untrusted. Symbolic links in intermediate or target positions
//! are refused before reading, writing, copying, or removing files, and
//! directories copied into an output tree are verified so no symlink (live or
//! dangling) escapes its root.

use std::{
    fs,
    io::{ErrorKind, Write as _},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use anyhow::{Context as _, bail};

/// Suffix of a partial file written beside its target before atomic rename.
const PARTIAL: &str = ".part";

/// Returns `path` relative to `out` when `path` is strictly below `out` with
/// normal path components only.
fn below<'a>(out: &Path, path: &'a Path) -> anyhow::Result<&'a Path> {
    path.strip_prefix(out)
        .ok()
        .filter(|rel| {
            rel.components().next().is_some()
                && rel.components().all(|c| matches!(c, Component::Normal(_)))
        })
        .with_context(|| {
            format!(
                "{} is not below the output directory {}",
                path.display(),
                out.display()
            )
        })
}

/// Fails when `path`, somewhere below `out`, is a symbolic link or one leads
/// to it from `out`.
pub(crate) fn check(out: &Path, path: &Path) -> anyhow::Result<()> {
    ensure_no_symlinks(out, below(out, path)?)
}

/// Removes the directory `path` below `out`, if present. Refuses when a
/// symbolic link leads to it from `out` or `path` itself is a symbolic link.
/// Symlink leaves inside `path` are unlinked without being followed.
pub(crate) fn remove(out: &Path, path: &Path) -> anyhow::Result<()> {
    check(out, path)?;
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e).with_context(|| {
            let hint = if cfg!(windows) {
                " (is the app still running?)"
            } else {
                ""
            };
            format!("remove {}{hint}", path.display())
        }),
        _ => Ok(()),
    }
}

/// Removes the file `path` below `out`, if present. Refuses when a symbolic
/// link leads to it from `out` or `path` itself is a symbolic link.
pub(crate) fn remove_file(out: &Path, path: &Path) -> anyhow::Result<()> {
    check(out, path)?;
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            Err(e).with_context(|| format!("remove {}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Atomically writes `bytes` to `path` below `out`, creating parent
/// directories and preserving existing regular-file permissions. Refuses when
/// a symbolic link leads to `path` from `out` or `path` itself is one.
pub(crate) fn write(out: &Path, path: &Path, bytes: impl AsRef<[u8]>) -> anyhow::Result<()> {
    replace(out, path, |partial| {
        let mut file = fs::File::create_new(partial)?;
        if let Ok(old) = fs::symlink_metadata(path)
            && old.is_file()
        {
            fs::set_permissions(partial, old.permissions())?;
        }
        file.write_all(bytes.as_ref())?;
        Ok(())
    })
}

/// Atomically copies `from` (with its permissions) to `path` below `out`.
/// Refuses when a symbolic link leads to `path` from `out` or `path` itself is
/// one.
pub(crate) fn copy(from: &Path, out: &Path, path: &Path) -> anyhow::Result<()> {
    replace(out, path, |partial| {
        fs::copy(from, partial)?;
        Ok(())
    })
}

fn replace(
    out: &Path,
    path: &Path,
    make: impl FnOnce(&Path) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    check(out, path)?;
    let dir = path.parent().unwrap_or(Path::new(""));
    fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    let partial = partial(dir);
    let made = make(&partial).and_then(|()| Ok(fs::rename(&partial, path)?));
    if made.is_err() {
        let _ = fs::remove_file(&partial);
    }
    made.with_context(|| format!("write {}", path.display()))
}

fn partial(dir: &Path) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!(".nsh-{}-{n}{PARTIAL}", std::process::id());
        let path = dir.join(name);
        if fs::symlink_metadata(&path).is_err() {
            return path;
        }
    }
}

/// Fails when any symbolic link in `dir` leads outside `root` (including
/// dangling links whose target does not exist yet).
pub(crate) fn ensure_links_stay_inside(dir: &Path, root: &Path) -> anyhow::Result<()> {
    ensure_links_stay_inside_skipping(dir, root, &[])
}

/// Like [`ensure_links_stay_inside`], skipping real directory entries whose file
/// name is listed in `skip_dirs` (such as `oh_modules` or `target` when
/// copying a package or crate tree). Symbolic links (including links whose name
/// is in `skip_dirs` or whose target points into a skipped directory) are always
/// checked so nothing copied through a symlink can escape `root`.
pub(crate) fn ensure_links_stay_inside_skipping(
    dir: &Path,
    root: &Path,
    skip_dirs: &[&str],
) -> anyhow::Result<()> {
    let canonical_root =
        dunce::canonicalize(root).with_context(|| format!("read {}", root.display()))?;
    let start = dunce::canonicalize(dir).with_context(|| format!("read {}", dir.display()))?;
    let mut visited = std::collections::HashSet::from([start.clone()]);
    let mut pending = vec![start];
    while let Some(cur_dir) = pending.pop() {
        for entry in
            fs::read_dir(&cur_dir).with_context(|| format!("read {}", cur_dir.display()))?
        {
            let entry = entry?;
            let (path, kind) = (entry.path(), entry.file_type()?);
            if kind.is_symlink() {
                let target = match dunce::canonicalize(&path) {
                    Ok(target) => target,
                    Err(_) => missing_target(&cur_dir, &path)
                        .with_context(|| format!("read {}", path.display()))?,
                };
                if !target.starts_with(&canonical_root) {
                    bail!(
                        "{} is a symbolic link to {}, outside {}",
                        path.display(),
                        target.display(),
                        canonical_root.display()
                    );
                }
                // If a symlink inside the copied tree targets an existing directory
                // (even one inside `skip_dirs`, e.g. `alias -> oh_modules`), validate
                // that directory's contents too so copying through `alias` cannot escape.
                if fs::symlink_metadata(&target).is_ok_and(|meta| meta.is_dir())
                    && visited.insert(target.clone())
                {
                    pending.push(target);
                }
            } else if kind.is_dir() {
                if !skip_dirs.is_empty()
                    && entry
                        .file_name()
                        .to_str()
                        .is_some_and(|name| skip_dirs.contains(&name))
                {
                    continue;
                }
                let canonical = dunce::canonicalize(&path)
                    .with_context(|| format!("read {}", path.display()))?;
                if visited.insert(canonical.clone()) {
                    pending.push(canonical);
                }
            }
        }
    }
    Ok(())
}

/// Resolves where `link` in `dir` points when its target does not exist yet:
/// existing prefixes are canonicalized along the way so `..` after a symlink
/// leaves the directory that symlink names.
fn missing_target(dir: &Path, link: &Path) -> std::io::Result<PathBuf> {
    let mut path = dunce::canonicalize(dir)?;
    for part in fs::read_link(link)?.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                path.pop();
            }
            part => {
                path.push(part);
                if let Ok(real) = dunce::canonicalize(&path) {
                    path = real;
                }
            }
        }
    }
    Ok(path)
}

/// Fails when `base` joined with any leading prefix of `rel` is a symbolic
/// link; `base` itself may be one. Components that do not exist yet are fine.
pub(crate) fn ensure_no_symlinks(base: &Path, rel: &Path) -> anyhow::Result<()> {
    let mut cur = base.to_path_buf();
    for comp in rel.components() {
        cur.push(comp);
        match fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_symlink() => {
                bail!(
                    "{} is a symbolic link: nsh does not write or remove files through it",
                    cur.display()
                );
            }
            Ok(_) => {}
            Err(err) if err.kind() == ErrorKind::NotFound => break,
            Err(err) => return Err(err).with_context(|| format!("read {}", cur.display())),
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    struct Dirs {
        root: PathBuf,
        project: PathBuf,
        outside: PathBuf,
    }

    impl Dirs {
        fn new(label: &str) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "nsh-hm-output-dir-{label}-{}-{id}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&root);
            let (project, outside) = (root.join("project"), root.join("outside"));
            fs::create_dir_all(&project).unwrap();
            fs::create_dir_all(outside.join("App")).unwrap();
            fs::write(outside.join("App/keep"), "secret").unwrap();
            Self {
                root,
                project,
                outside,
            }
        }

        fn kept(&self) -> bool {
            fs::read(self.outside.join("App/keep")).ok().as_deref() == Some(b"secret")
        }
    }

    impl Drop for Dirs {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn refuses_symlinked_output_dir_and_subdirectories_without_touching_outside() {
        let dirs = Dirs::new("symlink-out");
        let out = dirs.project.join("out");
        fs::create_dir_all(&out).unwrap();
        symlink(&dirs.outside, out.join("entry")).unwrap();

        assert!(write(&out, &out.join("entry/App/keep"), "clobbered").is_err());
        assert!(remove(&out, &out.join("entry")).is_err());
        assert!(remove(&out, &out.join("entry/App")).is_err());
        assert!(remove_file(&out, &out.join("entry/App/keep")).is_err());
        assert!(dirs.kept());

        // Symlinked default project subpath `.nsh/out/harmonyos`.
        symlink(&dirs.outside, dirs.project.join(".nsh")).unwrap();
        let err = ensure_no_symlinks(&dirs.project, Path::new(".nsh/out/harmonyos")).unwrap_err();
        assert!(err.to_string().contains("symbolic link"), "{err}");
        assert!(dirs.kept());
    }

    #[test]
    fn refuses_dangling_and_live_symlinks_escaping_root_on_copy() {
        let dirs = Dirs::new("links-inside");
        let pkg = dirs.project.join("pkg");
        fs::create_dir_all(pkg.join("a/b")).unwrap();
        fs::write(pkg.join("a/b/file.txt"), "ok").unwrap();
        symlink("..", pkg.join("a/up")).unwrap();
        symlink("file.txt", pkg.join("a/b/same.txt")).unwrap();
        symlink("missing-inside", pkg.join("a/b/dangling-ok")).unwrap();
        ensure_links_stay_inside(&pkg, &pkg).unwrap();

        // Dangling symlink whose lexical target escapes root must be refused (#9044).
        let link = pkg.join("a/b/escape");
        for target in [
            "../../../new",
            "../up/../new",
            dirs.outside.join("new").to_str().unwrap(),
            "../../../outside/App/keep",
        ] {
            symlink(target, &link).unwrap();
            assert!(
                ensure_links_stay_inside(&pkg, &pkg).is_err(),
                "expected refusal for {target}"
            );
            fs::remove_file(&link).unwrap();
        }
        assert!(dirs.kept());
    }

    #[test]
    fn refuses_symlink_pointing_into_skipped_dir_that_escapes_root() {
        let dirs = Dirs::new("symlink-into-skipped");
        let pkg = dirs.project.join("pkg");
        fs::create_dir_all(pkg.join("oh_modules")).unwrap();
        symlink(&dirs.outside, pkg.join("oh_modules/escape")).unwrap();
        // Skipped directory alone is ignored when not reachable via another path.
        ensure_links_stay_inside_skipping(&pkg, &pkg, &["oh_modules"]).unwrap();
        // A symlink inside `pkg` pointing into `oh_modules` makes it reachable on copy
        // and must be validated so `oh_modules/escape` is caught (#11).
        symlink("oh_modules", pkg.join("alias")).unwrap();
        assert!(ensure_links_stay_inside_skipping(&pkg, &pkg, &["oh_modules"]).is_err());
        assert!(dirs.kept());
    }
}
