//! Local metadata import. Only the fields in Profile cross the import boundary.
//! Never launch a file, resolve a hostname or forward arbitrary RDP settings.

use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::Read;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;

mod database;
#[cfg(test)]
mod tests;
mod text;

const MAX_FILE_SIZE: u64 = 16 * 1024 * 1024;
const MAX_RECORDS: usize = 20_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub domain: String,
    pub folder: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Report {
    pub profiles: Vec<Profile>,
    pub skipped: usize,
}

impl Report {
    fn add(&mut self, profile: Option<Profile>) -> Result<(), String> {
        if self.profiles.len() + self.skipped >= MAX_RECORDS {
            return Err("Too many entries. Import at most 20,000 rows at once.".into());
        }
        match profile {
            Some(profile) => self.profiles.push(profile),
            None => self.skipped += 1,
        }
        Ok(())
    }
}

/// Read a local .rdp, CSV or Devolutions SQLite file without changing the source.
/// A report may be empty when none of the records describe a usable RDP host.
pub fn read(path: &Path) -> Result<Report, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !path.is_file() {
        return Err("Choose an existing, readable file.".into());
    }
    match ext.as_str() {
        "db" | "sqlite" | "sqlite3" => database::read(path),
        "rdp" | "csv" | "tsv" => {
            let mut bytes = vec![];
            File::open(path)
                .and_then(|file| file.take(MAX_FILE_SIZE + 1).read_to_end(&mut bytes))
                .map_err(|_| "Could not read the selected file.")?;
            if bytes.len() as u64 > MAX_FILE_SIZE {
                return Err("Import files must be 16 MiB or smaller.".into());
            }
            let data = text::decode(bytes)?;
            if ext == "rdp" {
                let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                text::rdp(&data, name)
            } else {
                text::csv(&data)
            }
        }
        _ => Err("Choose an RDP file, a CSV export or a local RDM database.".into()),
    }
}

/// Accept bare hosts, IPv4, IPv6, host:port and [IPv6]:port. An unbracketed
/// IPv6 literal is always a host. Ports must agree if supplied in both fields.
pub fn parse_address(address: &str, port: &str) -> Result<(String, u16), String> {
    const INVALID: &str = "Enter a hostname or an IP address.";
    let value = address.trim();
    let (host, embedded) = if let Some(rest) = value.strip_prefix('[') {
        let (addr, suffix) = rest.split_once(']').ok_or(INVALID)?;
        let ipv6 = addr.parse::<Ipv6Addr>().map_err(|_| INVALID)?;
        let embedded = if suffix.is_empty() {
            None
        } else {
            Some(suffix.strip_prefix(':').ok_or(INVALID)?)
        };
        (ipv6.to_string(), embedded)
    } else if let Ok(ipv6) = value.parse::<Ipv6Addr>() {
        (ipv6.to_string(), None)
    } else {
        let (host, embedded) = value
            .split_once(':')
            .map_or((value, None), |(h, p)| (h, Some(p)));
        let dns = host.strip_suffix('.').unwrap_or(host);
        if dns.len() > 253
            || dns.split('.').any(|label| {
                label.is_empty()
                    || label.len() > 63
                    || label.starts_with('-')
                    || label.ends_with('-')
                    || !label
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            })
            || (dns.contains('.')
                && dns.bytes().all(|c| c.is_ascii_digit() || c == b'.')
                && dns.parse::<Ipv4Addr>().is_err())
        {
            return Err(INVALID.into());
        }
        (host.to_owned(), embedded)
    };
    let parse_port = |raw: &str| {
        raw.parse::<u16>()
            .ok()
            .filter(|&p| p > 0 && raw.bytes().all(|c| c.is_ascii_digit()))
            .ok_or("Enter a port between 1 and 65535.")
    };
    let embedded = embedded.map(parse_port).transpose()?;
    let selected = match port.trim() {
        "" => embedded.unwrap_or(3389),
        p => parse_port(p)?,
    };
    if embedded.is_some_and(|p| p != selected) {
        return Err("The host and port fields specify different ports.".into());
    }
    Ok((host, selected))
}

fn profile(
    name: &str,
    address: &str,
    port: &str,
    username: &str,
    domain: &str,
    folder: &str,
) -> Option<Profile> {
    let (host, port) = parse_address(address, port).ok()?;
    let mut username = username.trim();
    let mut domain = domain.trim();
    if let Some((prefix, user)) = username.split_once('\\') {
        if !domain.is_empty() && !prefix.eq_ignore_ascii_case(domain) {
            return None;
        }
        domain = prefix.trim();
        username = user.trim();
    }
    let name = if name.trim().is_empty() {
        &host
    } else {
        name.trim()
    };
    // RDM permits multiline labels. Collapse pasted line breaks in labels
    // only, without modifying login names or the connection address.
    let label = |value: &str| {
        if value.contains(['\r', '\n', '\t']) {
            value.split_whitespace().collect::<Vec<_>>().join(" ")
        } else {
            value.trim().to_owned()
        }
    };
    let (name, folder) = (label(name), label(folder));
    if [&name, username, domain, &folder]
        .iter()
        .any(|field| field.len() > 1024 || field.chars().any(char::is_control))
    {
        return None;
    }
    Some(Profile {
        name,
        host,
        port,
        username: username.into(),
        domain: domain.into(),
        folder,
    })
}
