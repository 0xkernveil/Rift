//! Exercise the real session worker, negotiation and TLS without a remote host.
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use ironrdp_core::{decode, encode_vec};
use ironrdp_pdu::nego::{ConnectionConfirm, ConnectionRequest, ResponseFlags, SecurityProtocol};
use ironrdp_pdu::x224::X224;
use rift_engine::{Config, Event, Handle, start};
use sha2::{Digest, Sha256};
use tokio_rustls::rustls::{
    ServerConfig, ServerConnection, StreamOwned, pki_types::PrivatePkcs8KeyDer,
};

const LIMIT: Duration = Duration::from_secs(8);

fn initiate(pin: Option<String>) -> (Handle, mpsc::Receiver<Event>, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = Config {
        host: "127.0.0.1".into(),
        port: listener.local_addr().unwrap().port(),
        username: "test-user".into(),
        domain: "test-domain".into(),
        password: "example-only".into(),
        width: 1280,
        height: 720,
        pin,
    };
    let (tx, rx) = mpsc::channel();
    let handle = start(config, move |event| {
        let _ = tx.send(event);
    })
    .unwrap();
    assert!(matches!(rx.recv_timeout(LIMIT), Ok(Event::Status(_))));
    let (mut socket, _) = listener.accept().unwrap();
    socket.set_read_timeout(Some(LIMIT)).unwrap();
    socket.set_write_timeout(Some(LIMIT)).unwrap();
    let mut header = [0; 4];
    socket.read_exact(&mut header).unwrap();
    let mut request = vec![0; usize::from(u16::from_be_bytes([header[2], header[3]]))];
    request[..4].copy_from_slice(&header);
    socket.read_exact(&mut request[4..]).unwrap();
    let parsed = decode::<X224<ConnectionRequest>>(&request).unwrap().0;
    assert_eq!(
        parsed.protocol,
        SecurityProtocol::HYBRID | SecurityProtocol::HYBRID_EX
    );
    for marker in ["test-user", "test-domain", "example-only"] {
        assert!(!String::from_utf8_lossy(&request).contains(marker));
    }
    (handle, rx, socket)
}

fn confirm(socket: &mut TcpStream, protocol: SecurityProtocol) {
    let response = X224(ConnectionConfirm::Response {
        flags: ResponseFlags::empty(),
        protocol,
    });
    socket.write_all(&encode_vec(&response).unwrap()).unwrap();
}

#[test]
fn dropping_while_negotiating_cancels_the_worker() {
    let (handle, rx, mut socket) = initiate(None);
    drop(handle);
    assert!(matches!(rx.recv_timeout(LIMIT), Ok(Event::Disconnected)));
    assert_eq!(socket.read(&mut [0]).unwrap(), 0);
    assert!(rx.recv_timeout(LIMIT).is_err());
}

#[test]
fn legacy_protocol_cannot_downgrade_nla() {
    let (_handle, rx, mut socket) = initiate(None);
    confirm(&mut socket, SecurityProtocol::SSL);
    assert!(matches!(rx.recv_timeout(LIMIT), Ok(Event::Error(_))));
    assert!(matches!(rx.recv_timeout(LIMIT), Ok(Event::Disconnected)));
}

#[test]
fn only_the_verified_leaf_permits_sign_in() {
    let identity = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let cert = identity.cert.der().clone();
    let pin: String = Sha256::digest(&cert)
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    let key = PrivatePkcs8KeyDer::from(identity.signing_key.serialize_der());
    #[allow(
        deprecated,
        reason = "Use the same classical TLS backend as the client"
    )]
    let crypto = tokio_rustls::rustls::crypto::ring::default_provider();
    let server = Arc::new(
        ServerConfig::builder_with_provider(Arc::new(crypto))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert], key.into())
            .unwrap(),
    );

    for supplied in [None, Some("A".repeat(64)), Some(pin.clone())] {
        let trusted = supplied.as_ref() == Some(&pin);
        let (_handle, rx, mut socket) = initiate(supplied);
        confirm(&mut socket, SecurityProtocol::HYBRID);
        let mut tls = StreamOwned::new(ServerConnection::new(server.clone()).unwrap(), socket);
        let mut data = [0; 4096];
        let first = tls.read(&mut data);
        assert!(matches!(rx.recv_timeout(LIMIT), Ok(Event::Status(_))));
        if trusted {
            assert!(first.unwrap() > 0);
            assert!(matches!(rx.recv_timeout(LIMIT), Ok(Event::Status(s)) if s == "Signing in"));
        } else {
            assert!(first.is_err());
            assert!(
                matches!(rx.recv_timeout(LIMIT), Ok(Event::Certificate { sha256 }) if sha256 == pin)
            );
            assert!(matches!(rx.recv_timeout(LIMIT), Ok(Event::Disconnected)));
        }
    }
}
