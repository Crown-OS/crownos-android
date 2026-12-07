//! Copying an APK where crown-agent may install it from.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use rustix::fs::OFlags;

const PRIVATE: u32 = 0o700;
const PRIVATE_FILE: u32 = 0o600;
const FILE_URI: &str = "file://";
const APK_SUFFIX: &str = ".apk";

/// Copies `apk` into `inbox` under a fresh name, since the agent deletes
/// each file after its install attempt, and returns that name.
pub fn copy_in(apk: &str, inbox: &Path) -> Result<String> {
    let source = Path::new(apk.strip_prefix(FILE_URI).unwrap_or(apk));
    if !source.is_file() {
        anyhow::bail!("{} is not a file", source.display());
    }
    DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE)
        .create(inbox)
        .with_context(|| format!("could not create {}", inbox.display()))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis());
    let name = format!("{}-{stamp}{APK_SUFFIX}", plain_stem(source));
    copy_new(source, &inbox.join(&name)).with_context(|| {
        format!(
            "could not copy {} into {}",
            source.display(),
            inbox.display()
        )
    })?;
    Ok(name)
}

/// Removes the copy of an APK that the daemon never took, and says so when
/// that fails.
pub fn discard(inbox: &Path, name: &str) {
    match fs::remove_file(inbox.join(name)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            eprintln!("crown-android: could not remove {name} from the inbox: {error}");
        }
        _ => {}
    }
}

/// Copies `source` into a new file at `target`. An existing file or a
/// planted symlink at `target` makes the copy fail.
fn copy_new(source: &Path, target: &Path) -> io::Result<u64> {
    let mut input = File::open(source)?;
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .custom_flags(OFlags::NOFOLLOW.bits() as i32)
        .open(target)?;
    io::copy(&mut input, &mut output)
}

/// The file stem with everything but letters, digits, `.`, `_` and `-`
/// replaced, so the name stays a plain file name.
fn plain_stem(source: &Path) -> String {
    let stem: String = source
        .file_stem()
        .map(|stem| stem.to_string_lossy())
        .unwrap_or_default()
        .chars()
        .map(|char| {
            if char.is_ascii_alphanumeric() || matches!(char, '.' | '_' | '-') {
                char
            } else {
                '_'
            }
        })
        .collect();
    let stem = stem.trim_start_matches('.');
    if stem.is_empty() {
        "app".to_owned()
    } else {
        stem.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_plain() {
        assert_eq!(plain_stem(Path::new("/tmp/My App (1).apk")), "My_App__1_");
        assert_eq!(plain_stem(Path::new("/tmp/..apk")), "app");
    }

    #[test]
    fn copies_into_a_private_inbox() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("cli-inbox-{}", std::process::id()));
        fs::create_dir_all(&root)?;
        let apk = root.join("notes.apk");
        fs::write(&apk, "apk")?;
        let inbox = root.join("data/crownos/inbox");
        let name = copy_in(&format!("file://{}", apk.display()), &inbox)?;
        assert!(name.starts_with("notes-") && name.ends_with(".apk"));
        assert_eq!(fs::read_to_string(inbox.join(&name))?, "apk");
        assert_eq!(fs::metadata(&inbox)?.permissions().mode() & 0o777, PRIVATE);
        assert!(copy_in(&root.join("missing.apk").display().to_string(), &inbox).is_err());
        discard(&inbox, &name);
        assert!(!inbox.join(&name).exists());
        discard(&inbox, &name);
        fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn a_planted_symlink_or_file_is_never_written_through() -> Result<()> {
        let root = std::env::temp_dir().join(format!("cli-inbox-planted-{}", std::process::id()));
        fs::create_dir_all(&root)?;
        let apk = root.join("notes.apk");
        fs::write(&apk, "apk")?;
        let victim = root.join("victim");
        fs::write(&victim, "keep")?;
        let planted_link = root.join("link.apk");
        std::os::unix::fs::symlink(&victim, &planted_link)?;
        assert!(copy_new(&apk, &planted_link).is_err());
        assert!(copy_new(&apk, &victim).is_err());
        assert_eq!(fs::read_to_string(&victim)?, "keep");
        fs::remove_dir_all(&root)?;
        Ok(())
    }
}
