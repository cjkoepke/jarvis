use anyhow::{bail, Context, Result};
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

pub fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    walk_dir(from, &mut HashSet::new(), &mut |entry, directory| {
        let destination = to.join(entry.strip_prefix(from)?);
        if directory {
            fs::create_dir_all(&destination).with_context(|| format!("creating {}", destination.display()))?;
        } else {
            fs::copy(entry, &destination).with_context(|| format!("copying to {}", destination.display()))?;
        }
        Ok(())
    })
}

fn walk_dir(dir: &Path, ancestors: &mut HashSet<PathBuf>, visit: &mut impl FnMut(&Path, bool) -> Result<()>) -> Result<()> {
    let canonical = dir.canonicalize().with_context(|| format!("reading {}", dir.display()))?;
    if !ancestors.insert(canonical.clone()) {
        bail!("symlink loop at {}", dir.display());
    }
    visit(dir, true)?;
    for entry in sorted_entries(dir)? {
        if entry.is_dir() {
            walk_dir(&entry, ancestors, visit)?;
        } else {
            visit(&entry, false)?;
        }
    }
    ancestors.remove(&canonical);
    Ok(())
}

/// Keeps the previous directory available for recovery if installing the replacement fails.
pub fn replace_dir(staged: &Path, target: &Path) -> Result<()> {
    let parent = target.parent().with_context(|| format!("{} has no folder", target.display()))?;
    fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    if target.symlink_metadata().is_err() {
        return fs::rename(staged, target).with_context(|| format!("writing {}", target.display()));
    }
    let temporary = tempfile::tempdir_in(parent)?;
    let backup = temporary.path().join("previous");
    fs::rename(target, &backup).with_context(|| format!("backing up {}", target.display()))?;
    if let Err(error) = fs::rename(staged, target) {
        if let Err(restore_error) = fs::rename(&backup, target) {
            let _ = temporary.keep();
            bail!(
                "writing {}: {error}; restoring {}: {restore_error}",
                target.display(),
                backup.display()
            );
        }
        return Err(error).with_context(|| format!("writing {}", target.display()));
    }
    Ok(())
}

/// Swaps in the new contents in one step, so nothing ever reads the file half written.
/// A symlink keeps pointing at the file it names, and that file keeps its permissions.
pub fn replace(file: &Path, contents: &str) -> Result<()> {
    let target = match file.canonicalize() {
        Ok(target) => target,
        Err(error) if file.is_symlink() => {
            return Err(error).with_context(|| format!("resolving configuration symlink {}", file.display()));
        }
        Err(_) => file.to_path_buf(),
    };
    let dir = target.parent().with_context(|| format!("{} has no folder", target.display()))?;
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;

    let mut replacement = NamedTempFile::new_in(dir).with_context(|| format!("writing next to {}", target.display()))?;
    replacement.write_all(contents.as_bytes())?;
    if let Ok(existing) = fs::metadata(&target) {
        fs::set_permissions(replacement.path(), existing.permissions())?;
    }
    replacement.as_file().sync_all()?;
    replacement
        .persist(&target)
        .with_context(|| format!("writing {}", target.display()))?;
    Ok(())
}

pub fn sorted_entries(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        entries.push(entry?.path());
    }
    entries.sort();
    Ok(entries)
}

pub fn has_extension(path: &Path, extension: &str) -> bool {
    path.is_file() && path.extension().is_some_and(|found| found == extension)
}

pub fn find_on_path(executable: &str) -> Option<PathBuf> {
    let search_path = std::env::var_os("PATH")?;
    std::env::split_paths(&search_path)
        .map(|dir| dir.join(executable))
        .find(|candidate| is_executable(candidate))
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
            return false;
        };
        // SAFETY: path is NUL-terminated and remains alive for the call.
        unsafe { libc::access(path.as_ptr(), libc::X_OK) == 0 }
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub fn same_contents(left: &Path, right: &Path, ignored_file_name: Option<&str>) -> bool {
    let (Ok(left_files), Ok(right_files)) = (relative_files(left), relative_files(right)) else {
        return false;
    };
    let is_ignored = |file: &PathBuf| ignored_file_name.is_some_and(|ignored| file.file_name().is_some_and(|name| name == ignored));
    let left_files: Vec<PathBuf> = left_files.into_iter().filter(|file| !is_ignored(file)).collect();
    let right_files: Vec<PathBuf> = right_files.into_iter().filter(|file| !is_ignored(file)).collect();

    left_files == right_files
        && left_files
            .iter()
            .all(|file| fs::read(left.join(file)).ok() == fs::read(right.join(file)).ok())
}

fn relative_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    walk_dir(root, &mut HashSet::new(), &mut |entry, directory| {
        if !directory {
            files.push(entry.strip_prefix(root)?.to_path_buf());
        }
        Ok(())
    })?;
    files.sort();
    Ok(files)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[test]
    fn aliases_within_a_skill_match_their_installed_copies_and_cycles_do_not() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        let dest = dir.path().join("dest");
        let assets = source.join("assets");
        fs::create_dir_all(&assets).unwrap();
        fs::write(assets.join("example"), "example").unwrap();
        symlink(&assets, source.join("alias")).unwrap();
        copy_dir(&source, &dest).unwrap();
        assert!(same_contents(&source, &dest, None));
        symlink(&dest, dest.join("loop")).unwrap();
        assert!(!same_contents(&source, &dest, None));
    }

    #[test]
    fn replacement_preserves_configuration_symlinks_even_when_the_target_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("settings.json");
        let link = dir.path().join("linked.json");
        symlink(&target, &link).unwrap();

        assert!(replace(&link, "{}").is_err());
        assert_eq!(fs::read_link(&link).unwrap(), target);
        assert!(!target.exists());

        replace(&target, "old").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
        replace(&link, "new").unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), target);
        assert_eq!(fs::read_to_string(&target).unwrap(), "new");
        assert_eq!(fs::metadata(&target).unwrap().permissions().mode() & 0o777, 0o640);
    }

    #[test]
    fn a_replaced_folder_leaves_nothing_behind_and_a_failed_swap_keeps_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("installed");
        let staged = dir.path().join("staged");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("version"), "old").unwrap();
        fs::create_dir(&staged).unwrap();
        fs::write(staged.join("version"), "new").unwrap();

        replace_dir(&staged, &target).unwrap();
        assert_eq!(fs::read_to_string(target.join("version")).unwrap(), "new");
        assert_eq!(sorted_entries(dir.path()).unwrap(), std::slice::from_ref(&target));

        assert!(replace_dir(&staged, &target).is_err());
        assert_eq!(fs::read_to_string(target.join("version")).unwrap(), "new");
        assert_eq!(sorted_entries(dir.path()).unwrap(), std::slice::from_ref(&target));
    }

    #[test]
    fn copy_dir_rejects_symlink_loops_and_is_executable_requires_exec_bits() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        let dest = dir.path().join("dest");
        fs::create_dir(&source).unwrap();
        symlink(&source, source.join("loop")).unwrap();
        assert!(copy_dir(&source, &dest).is_err());

        let file = dir.path().join("tool");
        fs::write(&file, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!is_executable(&file));
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(is_executable(&file));
    }
}
