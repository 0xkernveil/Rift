use super::*;

#[test]
fn address_forms() {
    for (address, port, expected, number) in [
        (" lab.example ", "", "lab.example", 3389),
        ("server_1:3398", "3398", "server_1", 3398),
        ("192.0.2.10", "65535", "192.0.2.10", 65535),
        ("[2001:db8::1]:3391", "", "2001:db8::1", 3391),
        ("[::1]", "1", "::1", 1),
        ("2001:0db8::1", "", "2001:db8::1", 3389),
    ] {
        assert_eq!(
            parse_address(address, port).unwrap(),
            (expected.into(), number)
        );
    }
}

#[test]
fn rejects_invalid_endpoints() {
    for address in [
        "",
        "   ",
        ":3390",
        "server:",
        "server:0",
        "[::1]:-1",
        "server:+42",
        "server:65536",
        "host:a",
        "::x",
        "[host]",
        "bad host",
        "ho\nst",
        "host..example",
        "-host",
        "host-",
        "192.0.2.256",
        "person@host",
        "https://example.com",
        "host/path",
        "example.com?token",
        "host;exit",
    ] {
        assert!(parse_address(address, "").is_err(), "{address:?}");
    }
    assert!(parse_address("server:3390", "3389").is_err());
    assert!(parse_address("server", "0").is_err());
    assert!(parse_address(&"a".repeat(64), "").is_err());
}

#[test]
fn multiline_labels_do_not_discard_valid_connections() {
    let entry = profile(
        "Lab\n\nSouth",
        "lab.example\r\n",
        "",
        "user",
        "",
        "Team\r\nA",
    )
    .unwrap();
    assert_eq!(entry.name, "Lab South");
    assert_eq!(entry.folder, "Team A");
    assert_eq!(entry.host, "lab.example");
    assert!(profile("Lab", "lab.\nexample", "", "", "", "").is_none());
    assert!(profile("Lab", "lab.example", "", "bad\nuser", "", "").is_none());
}

#[test]
fn only_allowlisted_rdp_fields_survive() {
    let data = "Full Address:s:[2001:db8::8]:3391\r\nUsername:s:LAB\\reader\r\n\
                password 51:b:discard\r\nalternate shell:s:ignored\r\n\
                redirectclipboard:i:1\r\ngatewayhostname:s:gateway.example\r\n";
    let report = text::rdp(data, "Remote").unwrap();
    assert_eq!(
        report.profiles,
        [Profile {
            name: "Remote".into(),
            host: "2001:db8::8".into(),
            port: 3391,
            username: "reader".into(),
            domain: "LAB".into(),
            folder: String::new(),
        }]
    );
    assert_eq!(report.skipped, 0);
    assert!(text::rdp("full address:i:1234", "Invalid").is_err());
    assert!(text::rdp("full address:s:server\nserver port:i:0", "Invalid").is_err());
}

#[test]
fn decodes_unicode_and_preserves_upns() {
    let data = "full address:s:lab.example\nusername:s:δοκιμή@example.com\nserver port:i:443";
    let bom = format!("\u{feff}{data}");
    for bytes in [
        data.as_bytes().to_vec(),
        bom.as_bytes().to_vec(),
        data.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        data.encode_utf16().flat_map(u16::to_be_bytes).collect(),
        bom.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        bom.encode_utf16().flat_map(u16::to_be_bytes).collect(),
    ] {
        let report = text::rdp(&text::decode(bytes).unwrap(), "Test").unwrap();
        assert_eq!(report.profiles[0].username, "δοκιμή@example.com");
        assert_eq!(report.profiles[0].port, 443);
    }
    assert!(text::decode(vec![0xff, 0xfe, 0]).is_err());
    assert!(text::decode(vec![0xfe, 0xff, 0xd8, 0x00]).is_err());
}

#[test]
fn csv_filters_protocols_and_invalid_rows() {
    let data = "Name,Group,Connection Type,URL,User Name,Domain,Port,Password\n\
                \"Lab, North\",Lab,RDPConfigured,lab.example,user,TEST,3393,discard\n\
                Shell,Lab,SSH,other.example,,,22,\n\
                Blank,Lab,RDP,,,,,\n\
                Bad,Lab,RDP,lab.example,,,0,\n\
                Short,Lab,RDP,missing.example\n\
                No domain,Lab,RDP,other.example,LAB\\reader,,,\n";
    let report = text::csv(data).unwrap();
    assert_eq!(report.skipped, 4);
    assert_eq!(
        report.profiles,
        [
            profile("Lab, North", "lab.example", "3393", "user", "TEST", "Lab").unwrap(),
            profile("No domain", "other.example", "", "reader", "LAB", "Lab").unwrap(),
        ]
    );
}

#[test]
fn accepts_spreadsheet_separators_and_generic_headers() {
    for data in [
        "sep=;\r\nDisplay Name;Host Name;Server Port\r\n;host.example;3395",
        "Title\tAddress\tPort\n\thost.example\t3395",
        "server\nhost.example:3395",
    ] {
        let report = text::csv(data).unwrap();
        assert_eq!(
            report.profiles,
            [profile("host.example", "host.example", "3395", "", "", "").unwrap()]
        );
    }
    assert!(text::csv("Name,Port\nTest,3389").is_err());
}
