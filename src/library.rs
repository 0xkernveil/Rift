//! Single-writer profile library. Passwords never enter the persistent model.
use rift_import::{Profile, parse_address};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    #[serde(flatten)]
    pub profile: Profile,
    favorite: bool,
    last_used: u64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Data {
    next_id: u64,
    entries: Vec<Entry>,
}

#[derive(Default)]
struct Preview {
    profiles: Vec<Profile>,
    skipped: usize,
    duplicates: usize,
}

pub struct Library {
    path: PathBuf,
    _lock: File,
    data: Data,
    preview: Preview,
}

impl Data {
    fn add(&mut self, profile: Profile) -> u64 {
        self.next_id += 1;
        self.entries.push(Entry {
            id: self.next_id,
            profile,
            favorite: false,
            last_used: 0,
        });
        self.next_id
    }

    fn entry(&mut self, id: u64) -> Result<&mut Entry> {
        self.entries
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or("Connection not found.".into())
    }
}

fn field<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("").trim()
}

fn validate(mut p: Profile) -> Result<Profile> {
    (p.host, p.port) = parse_address(&p.host, &p.port.to_string())?;
    if p.name.is_empty() {
        p.name = p.host.clone();
    }
    for s in [&p.name, &p.host, &p.username, &p.domain, &p.folder] {
        if s.chars().any(char::is_control) || s.len() > 1024 {
            return Err("Use shorter fields without control characters.".into());
        }
    }
    Ok(p)
}

fn identity(p: &Profile) -> (String, String, u16, String, String, String) {
    (
        p.name.clone(),
        p.host.to_lowercase(),
        p.port,
        p.username.to_lowercase(),
        p.domain.to_lowercase(),
        p.folder.clone(),
    )
}

impl Library {
    pub fn open(dir: &Path) -> Result<Self> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(|_| "Cannot create the Rift data folder.")?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(dir.join("library.lock"))
            .map_err(|_| "Cannot open the library lock.")?;
        lock.try_lock()
            .map_err(|_| "This library is already open in another copy of Rift.")?;
        let path = dir.join("profiles.json");
        let data = match File::open(&path) {
            Ok(f) => serde_json::from_reader(f)
                .map_err(|_| "Rift cannot read profiles.json. The file has been left untouched.")?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Data::default(),
            Err(_) => return Err("Cannot access profiles.json.".into()),
        };
        Ok(Self {
            path,
            _lock: lock,
            data,
            preview: Preview::default(),
        })
    }

    fn save(&mut self, next: Data) -> Result<()> {
        let write = || -> std::io::Result<()> {
            let mut out = tempfile::NamedTempFile::new_in(self.path.parent().unwrap())?;
            serde_json::to_writer_pretty(&mut out, &next)?;
            out.as_file().sync_all()?;
            out.persist(&self.path)?;
            Ok(())
        };
        write().map_err(
            |_| "Could not save your library. Check available disk space and permissions.",
        )?;
        self.data = next;
        Ok(())
    }

    pub fn find(&self, id: u64) -> Option<&Entry> {
        self.data.entries.iter().find(|e| e.id == id)
    }

    fn preview(&mut self, paths: &Value) -> Result<Value> {
        self.preview = Preview::default();
        let mut batch = Preview::default();
        let mut seen: HashSet<_> = self
            .data
            .entries
            .iter()
            .map(|e| identity(&e.profile))
            .collect();
        let paths = paths.as_array().ok_or("Select an import file.")?;
        for path in paths {
            let report = rift_import::read(Path::new(path.as_str().ok_or("Invalid path.")?))?;
            batch.skipped += report.skipped;
            for profile in report.profiles {
                let Ok(p) = validate(profile) else {
                    batch.skipped += 1;
                    continue;
                };
                if seen.insert(identity(&p)) {
                    batch.profiles.push(p)
                } else {
                    batch.duplicates += 1
                }
            }
        }
        let result = json!({"profiles":batch.profiles, "skipped":batch.skipped,"duplicates":batch.duplicates});
        self.preview = batch;
        Ok(result)
    }

    pub fn command(&mut self, req: Value) -> Result<Value> {
        let mut id = req["id"].as_u64().unwrap_or(0);
        let mut next = self.data.clone();
        match field(&req, "op") {
            "list" => return Ok(json!({"entries":self.data.entries})),
            "preview" => return self.preview(&req["paths"]),
            "import" => {
                let profiles = std::mem::take(&mut self.preview.profiles);
                for p in profiles {
                    let added = next.add(p);
                    if id == 0 {
                        id = added
                    }
                }
                if id == 0 {
                    return Err("No new connections to import.".into());
                }
            }
            "save" => {
                let (host, port) = parse_address(field(&req, "host"), field(&req, "port"))?;
                let profile = validate(Profile {
                    name: field(&req, "name").into(),
                    host,
                    port,
                    username: field(&req, "username").into(),
                    domain: field(&req, "domain").into(),
                    folder: field(&req, "folder").into(),
                })?;
                if id == 0 {
                    id = next.add(profile)
                } else {
                    let e = next.entry(id)?;
                    if profile.host != e.profile.host || profile.port != e.profile.port {
                        e.last_used = 0
                    }
                    e.profile = profile;
                }
            }
            "star" => {
                let e = next.entry(id)?;
                e.favorite = !e.favorite;
            }
            "connected" => {
                next.entry(id)?.last_used = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs()
            }
            "delete" => next.entries.retain(|e| e.id != id),
            _ => return Err("Unknown library command.".into()),
        }
        self.save(next)?;
        Ok(json!({"id":id}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    #[test]
    fn library_round_trip_and_privacy() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::open(dir.path()).unwrap();
        assert!(Library::open(dir.path()).is_err());
        let res = lib
            .command(json!({"op":"save","host":"host.example:3391","password":"do-not-store"}))
            .unwrap();
        assert_eq!(res["id"], 1);
        lib.command(json!({"op":"star","id":1})).unwrap();
        lib.command(json!({"op":"connected","id":1})).unwrap();
        let path = lib.path.clone();
        drop(lib);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(!fs::read_to_string(path).unwrap().contains("do-not-store"));
        let mut lib = Library::open(dir.path()).unwrap();
        let e = lib.find(1).unwrap();
        assert!(e.favorite && e.last_used > 0);
        assert_eq!(e.profile.port, 3391);
        assert!(
            lib.command(json!({"op":"save","id":1,"host":"bad host"}))
                .is_err()
        );
        lib.command(json!({"op":"delete","id":1})).unwrap();
        assert!(lib.find(1).is_none());
    }
    #[test]
    fn preview_does_not_write_and_reimport_is_safe() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::open(dir.path()).unwrap();
        let path = dir.path().join("demo.rdp");
        fs::write(&path, "full address:s:desktop.example\r\n").unwrap();
        let req = json!({"op":"preview","paths":[path,path]});
        let p = lib.command(req.clone()).unwrap();
        assert_eq!(p["duplicates"], 1);
        assert!(!lib.path.exists());
        lib.command(json!({"op":"import"})).unwrap();
        assert_eq!(lib.command(req).unwrap()["duplicates"], 2);
        assert_eq!(lib.data.entries.len(), 1);
    }
    #[test]
    fn corrupt_library_is_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        fs::write(&path, "broken").unwrap();
        assert!(Library::open(dir.path()).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "broken");
    }
}
