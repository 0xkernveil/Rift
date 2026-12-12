use crate::{Report, profile};
use quick_xml::escape::unescape;
use rusqlite::{Connection, OpenFlags, Row};
use std::path::Path;

const UNSUPPORTED: &str =
    "Could not read this RDM database. Try a CSV export with a Host or URL column.";

pub(super) fn read(path: &Path) -> Result<Report, String> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| "Could not open the RDM database for reading.")?;
    extract(&db)
}

// Project simple element text in SQLite. The RDM DATA column can contain
// unrelated private fields, so never select it into application memory.
// Only compile-time tag names are used to construct this statement.
fn element(tag: &'static str) -> String {
    let start = format!("(instr(DATA, '<{tag}>') + {})", tag.len() + 2);
    let len = format!("(instr(DATA, '</{tag}>') - {start})");
    format!(
        "CASE WHEN instr(DATA, '<{tag}>') = 0 THEN ''
              WHEN {len} BETWEEN 0 AND 4096 THEN substr(DATA, {start}, {len})
         END"
    )
}

fn field(row: &Row<'_>, index: usize) -> Option<String> {
    let raw = row.get::<_, String>(index).ok()?;
    if raw.contains('<') {
        return None;
    }
    Some(unescape(&raw).ok()?.into_owned())
}

fn extract(db: &Connection) -> Result<Report, String> {
    db.execute_batch("PRAGMA trusted_schema = OFF; PRAGMA query_only = ON;")
        .map_err(|_| UNSUPPORTED)?;
    // RDM also permits nesting sessions under another session. Rift uses
    // folders, so preserve the immediate parent label when no group is set.
    let folder = if db.prepare("SELECT ID, ParentID FROM Connections").is_ok() {
        "coalesce(nullif(GroupName, ''), (
            SELECT substr(parent.Name, 1, 1025) FROM Connections AS parent
            WHERE parent.ID = Connections.ParentID AND parent.ConnectionType = 1
            LIMIT 1
        ), '')"
    } else {
        "ifnull(GroupName, '')"
    };
    let sql = format!(
        "SELECT ConnectionType = 1 AND
              (instr(DATA, '<ConnectionType>RDPConfigured</ConnectionType>') > 0
                OR instr(DATA, '<ConnectionType>RDP</ConnectionType>') > 0),
            CASE WHEN length(ifnull(Name, '')) <= 1024 THEN ifnull(Name, '') END,
            substr({folder}, 1, 1025),
            {}, {}, {}, {}
         FROM Connections",
        element("Url"),
        element("Port"),
        element("UserName"),
        element("Domain")
    );
    let mut statement = db.prepare(&sql).map_err(|_| UNSUPPORTED)?;
    let mut rows = statement.query([]).map_err(|_| UNSUPPORTED)?;
    let mut report = Report::default();
    while let Some(row) = rows.next().map_err(|_| UNSUPPORTED)? {
        let entry = || {
            if !row.get::<_, bool>(0).ok()? {
                return None;
            }
            profile(
                &row.get::<_, String>(1).ok()?,
                &field(row, 3)?,
                &field(row, 4)?,
                &field(row, 5)?,
                &field(row, 6)?,
                &row.get::<_, String>(2).ok()?,
            )
        };
        report.add(entry())?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_configured_rdp_metadata() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE Connections (Name TEXT, GroupName TEXT, ConnectionType INT, DATA TEXT);
             INSERT INTO Connections VALUES
                ('North', 'Production', 1, '<Connection><ConnectionType>RDPConfigured</ConnectionType><Url>host.example</Url><RDP><UserName>a&amp;b</UserName><Domain>TEST</Domain><Port>3390</Port></RDP></Connection>'),
                ('Other', '', 2, '<Connection><Url>other.example</Url></Connection>'),
                ('Missing', '', 1, '<Connection><ConnectionType>RDP</ConnectionType></Connection>'),
                ('Bad', '', 1, '<Connection><ConnectionType>RDP</ConnectionType><Url>malformed.example</Url><Port>42</Connection>'),
                ('Nested', '', 1, '<Connection><ConnectionType>RDP</ConnectionType><Url>nested.example</Url><UserName><Other>skip</Other></UserName></Connection>');"
        ).unwrap();
        let report = extract(&db).unwrap();
        assert_eq!(report.skipped, 4);
        assert_eq!(
            report.profiles,
            [profile("North", "host.example", "3390", "a&b", "TEST", "Production").unwrap()]
        );
        assert!(db.execute("DELETE FROM Connections", []).is_err());
    }

    #[test]
    fn preserves_parent_name_for_ungrouped_child() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE Connections (ID INT PRIMARY KEY, ParentID INT, Name TEXT, GroupName TEXT, ConnectionType INT, DATA TEXT);
             INSERT INTO Connections VALUES
                (1, NULL, 'Office', '', 1, '<Connection><ConnectionType>RDP</ConnectionType><Url>host.example</Url></Connection>'),
                (2, 1, 'Child', '', 1, '<Connection><ConnectionType>RDP</ConnectionType><Url>child.example</Url></Connection>'),
                (3, 1, 'Grouped', 'Lab', 1, '<Connection><ConnectionType>RDP</ConnectionType><Url>grouped.example</Url></Connection>');"
        ).unwrap();
        let report = extract(&db).unwrap();
        let folder = |name| {
            &report
                .profiles
                .iter()
                .find(|p| p.name == name)
                .unwrap()
                .folder
        };
        assert_eq!(folder("Office"), "");
        assert_eq!(folder("Child"), "Office");
        assert_eq!(folder("Grouped"), "Lab");
    }

    #[test]
    fn rejects_other_sqlite_schemas() {
        assert!(extract(&Connection::open_in_memory().unwrap()).is_err());
    }
}
