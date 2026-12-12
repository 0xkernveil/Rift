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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificate: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    credential_id: Option<String>,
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
            certificate: None,
            credential_id: None,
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
        let op = field(&req, "op");
        if op == "list" {
            let entries = self
                .data
                .entries
                .iter()
                .map(|entry| {
                    let mut row = json!(entry);
                    row["cover"] = Value::from(crate::covers::name(entry.id));
                    row
                })
                .collect::<Vec<_>>();
            let mut result = json!({});
            result["entries"] = Value::Array(entries);
            return Ok(result);
        }
        if op == "preview" {
            return self.preview(&req["paths"]);
        }

        let mut id = req["id"].as_u64().unwrap_or(0);
        let mut next = self.data.clone();
        match op {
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
            "trust" => {
                let entry = next.entry(id)?;
                let fp = field(&req, "fingerprint");
                if entry.certificate.is_some()
                    || entry.profile.host != field(&req, "host")
                    || Some(u64::from(entry.profile.port)) != req["port"].as_u64()
                    || fp.len() != 64
                    || !fp.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return Err("The connection or certificate changed. Check it again.".into());
                }
                entry.certificate = Some(fp.to_ascii_uppercase());
            }
            "forget_certificate" => next.entry(id)?.certificate = None,
            "validate" | "save" => {
                let (host, port) = parse_address(field(&req, "host"), field(&req, "port"))?;
                let profile = validate(Profile {
                    name: field(&req, "name").into(),
                    host,
                    port,
                    username: field(&req, "username").into(),
                    domain: field(&req, "domain").into(),
                    folder: field(&req, "folder").into(),
                })?;
                if field(&req, "op") == "validate" {
                    return Ok(json!(profile));
                }
                if id == 0 {
                    id = next.add(profile)
                } else {
                    let e = next.entry(id)?;
                    if profile.host != e.profile.host || profile.port != e.profile.port {
                        e.certificate = None;
                        e.credential_id = None;
                        e.last_used = 0;
                    }
                    if profile.username != e.profile.username || profile.domain != e.profile.domain
                    {
                        e.credential_id = None;
                    }
                    e.profile = profile;
                }
                if let Some(value) = req.get("credential_id") {
                    let e = next.entry(id)?;
                    e.credential_id = match value.as_str() {
                        Some(s)
                            if s.len() == 32
                                && s.bytes().all(|b| b.is_ascii_hexdigit())
                                && !e.profile.username.is_empty() =>
                        {
                            Some(s.into())
                        }
                        None if value.is_null() => None,
                        _ => return Err("Invalid Keychain reference or missing username.".into()),
                    };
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
    fn trust_and_credentials_are_scoped_and_survive_restart() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::open(dir.path()).unwrap();
        let mut save = json!({"op":"save","host":"lab.example","username":"alpha","credential_id":"a".repeat(32)});
        lib.command(save.clone()).unwrap();
        let mut trust = json!({"op":"trust","id":1,"host":"lab.example","port":3389,"fingerprint":"f".repeat(64)});
        lib.command(trust.clone()).unwrap();
        assert!(lib.command(trust.clone()).is_err());
        drop(lib);
        let mut lib = Library::open(dir.path()).unwrap();
        let e = lib.find(1).unwrap();
        assert_eq!(e.certificate, Some("F".repeat(64)));
        assert_eq!(e.credential_id, Some("a".repeat(32)));
        save.as_object_mut().unwrap().remove("credential_id");
        save["id"] = json!(1);
        save["username"] = json!("beta");
        lib.command(save.clone()).unwrap();
        assert!(lib.find(1).unwrap().credential_id.is_none());
        assert!(lib.find(1).unwrap().certificate.is_some());
        save["port"] = json!("3390");
        lib.command(save).unwrap();
        assert!(lib.find(1).unwrap().certificate.is_none());
        assert!(lib.command(trust.clone()).is_err());
        trust["port"] = json!(3390);
        lib.command(trust).unwrap();
        lib.command(json!({"op":"forget_certificate","id":1}))
            .unwrap();
        assert!(lib.find(1).unwrap().certificate.is_none());
    }

    #[test]
    fn legacy_entry_loads_without_trust_or_keychain_and_validation_is_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        let raw=json!({"next_id":1,"entries":[{"id":1,"host":"host.example","name":"Lab","domain":"","username":"","port":3389,"folder":"","favorite":true,"last_used":0}]}).to_string();
        fs::write(&path, &raw).unwrap();
        let mut lib = Library::open(dir.path()).unwrap();
        let e = lib.find(1).unwrap();
        assert!(e.certificate.is_none() && e.credential_id.is_none());
        let res = lib
            .command(json!({"op":"validate","host":"demo.example:3391"}))
            .unwrap();
        assert_eq!(res["port"], 3391);
        assert_eq!(fs::read_to_string(path).unwrap(), raw);
    }

    #[test]
    fn covers_follow_profiles_through_edits_and_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::open(dir.path()).unwrap();
        for host in ["one.example", "two.example"] {
            lib.command(json!({"op":"save","host":host})).unwrap();
        }
        let rows = lib.command(json!({"op":"list"})).unwrap();
        let old = &rows["entries"][1]["cover"];
        assert_ne!(old, &rows["entries"][0]["cover"]);
        lib.command(json!({"op":"delete","id":1})).unwrap();
        lib.command(json!({"op":"save","id":2,"host":"new.example","name":"Edited"}))
            .unwrap();
        assert!(!fs::read_to_string(&lib.path).unwrap().contains("cover"));
        drop(lib);
        let mut reopened = Library::open(dir.path()).unwrap();
        assert_eq!(
            *old,
            reopened.command(json!({"op":"list"})).unwrap()["entries"][0]["cover"]
        );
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
