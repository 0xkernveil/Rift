use crate::{Report, profile};
use csv::{ReaderBuilder, StringRecord};

pub(super) fn decode(bytes: Vec<u8>) -> Result<String, String> {
    const INVALID: &str = "Use UTF-8 or UTF-16 for your export.";
    let (data, little_endian) = match bytes.as_slice() {
        [0xff, 0xfe, rest @ ..] => (rest, true),
        [0xfe, 0xff, rest @ ..] => (rest, false),
        [_, 0, _, 0, ..] => (&bytes[..], true),
        [0, _, 0, _, ..] => (&bytes[..], false),
        _ => {
            let mut decoded = String::from_utf8(bytes).map_err(|_| INVALID)?;
            if decoded.starts_with('\u{feff}') {
                decoded.remove(0);
            }
            return Ok(decoded);
        }
    };
    let (pairs, trailing) = data.as_chunks::<2>();
    if !trailing.is_empty() {
        return Err(INVALID.into());
    }
    let units = pairs.iter().map(|&pair| {
        if little_endian {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        }
    });
    char::decode_utf16(units)
        .collect::<Result<_, _>>()
        .map_err(|_| INVALID.into())
}

pub(super) fn rdp(data: &str, name: &str) -> Result<Report, String> {
    let (mut host, mut port, mut user, mut domain) = ("", "", "", "");
    for line in data.lines() {
        let mut parts = line.splitn(3, ':').map(str::trim);
        if let (Some(key), Some(kind), Some(value)) = (parts.next(), parts.next(), parts.next()) {
            match (
                key.to_ascii_lowercase().as_str(),
                kind.to_ascii_lowercase().as_str(),
            ) {
                ("full address", "s") => host = value,
                ("server port", "i") => port = value,
                ("username", "s") => user = value,
                ("domain", "s") => domain = value,
                _ => {}
            }
        }
    }
    let entry = profile(name, host, port, user, domain, "")
        .ok_or("The RDP file has no usable full address or contains invalid connection fields.")?;
    Ok(Report {
        profiles: vec![entry],
        skipped: 0,
    })
}

fn normalized(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

struct Columns {
    host: usize,
    name: Option<usize>,
    port: Option<usize>,
    username: Option<usize>,
    domain: Option<usize>,
    folder: Option<usize>,
    protocol: Option<usize>,
}

impl Columns {
    fn new(headers: &StringRecord) -> Option<Self> {
        let words: Vec<_> = headers.iter().map(normalized).collect();
        let find = |names: &[&str]| {
            names
                .iter()
                .find_map(|name| words.iter().position(|w| w == name))
        };
        Some(Self {
            host: find(&[
                "host",
                "hostname",
                "fulladdress",
                "server",
                "address",
                "ipaddress",
                "computername",
                "computer",
                "url",
            ])?,
            name: find(&[
                "name",
                "displayname",
                "connectionname",
                "entryname",
                "title",
            ]),
            port: find(&["port", "serverport", "rdpport"]),
            username: find(&["username", "rdpusername", "user", "login"]),
            domain: find(&["domain", "rdpdomain"]),
            folder: find(&["folder", "group", "groupname", "folderpath", "path"]),
            protocol: find(&["connectiontype", "protocol", "entrytype", "type"]),
        })
    }

    fn parse(&self, row: &StringRecord) -> Option<crate::Profile> {
        let get = |column: Option<usize>| column.and_then(|index| row.get(index)).unwrap_or("");
        let protocol = get(self.protocol).trim();
        if !protocol.is_empty()
            && !matches!(
                normalized(protocol).as_str(),
                "1" | "rdp"
                    | "rdpconfigured"
                    | "microsoftremotedesktop"
                    | "remotedesktop"
                    | "remotedesktoprdp"
                    | "rdpmicrosoftremotedesktop"
            )
        {
            return None;
        }
        profile(
            get(self.name),
            row.get(self.host)?,
            get(self.port),
            get(self.username),
            get(self.domain),
            get(self.folder),
        )
    }
}

pub(super) fn csv(data: &str) -> Result<Report, String> {
    let data = match data.split_once('\n') {
        Some((first, rest))
            if ["sep=,", "sep=;", "sep=\t"].contains(&first.trim_end_matches('\r')) =>
        {
            rest
        }
        _ => data,
    };
    for &delimiter in b",;\t" {
        let mut reader = ReaderBuilder::new()
            .delimiter(delimiter)
            .from_reader(data.as_bytes());
        let Some(columns) = reader.headers().ok().and_then(Columns::new) else {
            continue;
        };
        let mut report = Report::default();
        for row in reader.records() {
            report.add(row.ok().and_then(|r| columns.parse(&r)))?;
        }
        return Ok(report);
    }
    Err("The CSV needs a header row with a Host, Address, Server or URL column.".into())
}
