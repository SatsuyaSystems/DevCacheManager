use crate::Language;
use serde_json::{Value, json};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

pub struct Preferences {
    pub language: Language,
    pub roots: Vec<PathBuf>,
    pub protected: Vec<PathBuf>,
    pub caches: bool,
}

// Keep readable JSON for normal paths while preserving arbitrary Linux filenames.
fn encode(paths: &[PathBuf]) -> Vec<Value> {
    paths
        .iter()
        .map(|p| match p.to_str() {
            Some(s) => json!(s),
            None => json!(p.as_os_str().as_bytes()),
        })
        .collect()
}

fn decode(list: Option<&Value>) -> io::Result<Vec<PathBuf>> {
    let Some(list) = list else { return Ok(vec![]) };
    list.as_array()
        .ok_or(io::ErrorKind::InvalidData)?
        .iter()
        .map(|v| {
            let path = match v.as_str() {
                Some(s) => PathBuf::from(s),
                None => PathBuf::from(OsString::from_vec(serde_json::from_value(v.clone())?)),
            };
            if !path.is_absolute() || path.as_os_str().as_bytes().contains(&0) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            Ok(path)
        })
        .collect()
}

pub fn normalize(paths: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for path in paths {
        let absolute = std::path::absolute(&path).unwrap_or(path);
        let canonical = absolute.canonicalize().unwrap_or(absolute);
        if !out.contains(&canonical) {
            out.push(canonical);
        }
    }
    out
}

fn read(config: &Path) -> io::Result<Value> {
    match fs::read(config) {
        Ok(data) => {
            let value: Value = serde_json::from_slice(&data)?;
            if !value.is_object() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            Ok(value)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e),
    }
}

pub fn saved_protection(config: &Path) -> io::Result<Vec<PathBuf>> {
    decode(read(config)?.get("protected"))
}

impl Preferences {
    pub fn load(config: &Path, home: &Path, given: Vec<PathBuf>) -> io::Result<Self> {
        let settings = read(config)?;
        let from_cli = !given.is_empty();
        let mut roots = if from_cli {
            given
        } else {
            decode(settings.get("roots"))?
        };
        if roots.is_empty() {
            // Migrate the single root from DevCache Manager 0.1.
            let initial = settings["root"]
                .as_str()
                .map(PathBuf::from)
                .or_else(|| {
                    ["dev", "Projects", "Projekte", "Code", "src"]
                        .iter()
                        .map(|name| home.join(name))
                        .find(|p| p.is_dir())
                })
                .unwrap_or_else(|| home.to_owned());
            roots.push(initial);
        }
        Ok(Self {
            language: Language::from_code(settings["language"].as_str()),
            roots: normalize(roots),
            protected: decode(settings.get("protected"))?,
            caches: !from_cli && settings["caches"].as_bool().unwrap_or(true),
        })
    }

    pub fn save(&self, config: &Path, previous_protection: &[PathBuf]) -> io::Result<()> {
        let value = json!({
            "language":self.language.code(),
            "roots":encode(&self.roots),
            "protected":encode(&self.protected),
            "caches":self.caches,
        });
        let parent = config.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        // Lock the directory because persisting the temporary file replaces
        // the settings file's inode. A stale window must never undo protection.
        let directory = fs::File::open(parent)?;
        directory.lock()?;
        let saved = saved_protection(config)?;
        if saved != previous_protection && saved != self.protected {
            return Err(io::Error::other(self.language.t(
                "Protected folders changed in another window. Reopen the app to load them.",
                "Die Schutzliste wurde in einem anderen Fenster geändert. Öffne die App erneut, um sie zu laden.",
            )));
        }
        let mut tmp = NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(&mut tmp, &value)?;
        tmp.as_file().sync_all()?;
        tmp.persist(config)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_root_migrates_and_multiple_folders_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let config = p.join("settings.json");
        fs::write(
            &config,
            json!({"root":p.join("old"),"language":"de","caches":false}).to_string(),
        )
        .unwrap();
        let mut prefs = Preferences::load(&config, p, vec![]).unwrap();
        assert_eq!(prefs.language, Language::German);
        assert_eq!(prefs.roots, vec![p.join("old")]);
        prefs.roots.push(p.join("new"));
        prefs
            .protected
            .push(p.join(OsString::from_vec(vec![0xff, 0x72])));
        prefs.save(&config, &[]).unwrap();
        let loaded = Preferences::load(&config, p, vec![]).unwrap();
        assert_eq!(loaded.roots, prefs.roots);
        assert_eq!(loaded.protected, prefs.protected);
        assert!(!loaded.caches);
        let cli =
            Preferences::load(&config, p, vec![p.into(), p.join("."), p.join("other")]).unwrap();
        assert_eq!(cli.roots, vec![p.to_path_buf(), p.join("other")]);
        assert_eq!(cli.protected, prefs.protected);
    }

    #[test]
    fn another_window_cannot_overwrite_new_protections() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("settings.json");
        let stale = Preferences::load(&config, dir.path(), vec![]).unwrap();
        let mut current = Preferences::load(&config, dir.path(), vec![]).unwrap();
        current.protected.push(dir.path().join("important"));
        current.save(&config, &[]).unwrap();
        assert!(stale.save(&config, &[]).is_err());
        let saved = saved_protection(&config).unwrap();
        assert_eq!(saved, current.protected);
        current.protected.clear();
        current.save(&config, &saved).unwrap();
        assert!(saved_protection(&config).unwrap().is_empty());
    }

    #[test]
    fn malformed_protection_is_not_silently_discarded() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        fs::write(&file, r#"{"protected":["relative"]}"#).unwrap();
        assert!(saved_protection(&file).is_err());
    }
}
