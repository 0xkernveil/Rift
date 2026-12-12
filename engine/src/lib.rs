//! One independent worker per open desktop. No process-wide runtime, polling
//! timer or network connection is created until the user calls [start].
#![forbid(unsafe_code)]

mod input;
mod session;
mod tls;

use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Duration;

use ironrdp_connector as connector;
use ironrdp_connector::sspi::generator::NetworkRequest;
use ironrdp_connector::{ClientConnector, ConnectorErrorExt, Credentials, DesktopSize};
use ironrdp_pdu::gcc::{ConnectionType, KeyboardType};
use ironrdp_pdu::nego::NegoRequestData;
use ironrdp_pdu::rdp::capability_sets::{MajorPlatformType, RailSupportLevel};
use ironrdp_pdu::rdp::client_info::CompressionType;
use ironrdp_tokio::{NetworkClient, TokioFramed};
use tokio::net::TcpStream;
use tokio::sync::{Notify, mpsc};
use tokio::time::timeout;
use tokio_rustls::client::TlsStream;

type Transport = TokioFramed<TlsStream<TcpStream>>;
type Callback = dyn FnMut(Event) + Send;

pub struct Config {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub domain: String,
    pub password: String,
    pub width: u16,
    pub height: u16,
    /// Optional SHA-256 leaf fingerprint previously verified for this endpoint.
    pub pin: Option<String>,
}

pub enum Event {
    Status(String),
    /// TLS was rejected. Verify this hex fingerprint before retrying with a pin.
    Certificate {
        sha256: String,
    },
    /// A complete RGBA8 framebuffer, top row first.
    Frame {
        width: u16,
        height: u16,
        rgba: Vec<u8>,
    },
    Error(String),
    Disconnected,
}

pub struct Handle {
    input: mpsc::Sender<input::Input>,
    stop: Arc<Notify>,
}

impl Handle {
    pub fn disconnect(&self) {
        self.stop.notify_one();
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.disconnect();
    }
}

enum Failure {
    Certificate(String),
    Message(&'static str),
}

impl From<&'static str> for Failure {
    fn from(message: &'static str) -> Self {
        Self::Message(message)
    }
}

/// Starts a worker and returns without waiting for DNS or authentication.
/// All events arrive in order on that thread, ending with [Event::Disconnected].
pub fn start(
    config: Config,
    mut callback: impl FnMut(Event) + Send + 'static,
) -> io::Result<Handle> {
    let (input, rx) = mpsc::channel(1024);
    let stop = Arc::new(Notify::new());
    let signal = stop.clone();
    std::thread::Builder::new()
        .name("rift-session".to_owned())
        .spawn(move || {
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|_| "Could not start the session worker.")?;
                let result = runtime.block_on(run(config, rx, &mut callback, &signal));
                // A cancelled system DNS lookup may still be unwinding.
                runtime.shutdown_background();
                result
            }));
            match outcome {
                Ok(Ok(())) => {}
                Ok(Err(Failure::Certificate(sha256))) => callback(Event::Certificate { sha256 }),
                Ok(Err(Failure::Message(message))) => callback(Event::Error(message.into())),
                Err(_) => callback(Event::Error("The session stopped unexpectedly.".into())),
            }
            callback(Event::Disconnected);
        })?;
    Ok(Handle { input, stop })
}

async fn run(
    config: Config,
    input: mpsc::Receiver<input::Input>,
    callback: &mut Callback,
    stop: &Notify,
) -> Result<(), Failure> {
    let (connection, transport) = tokio::select! {
        biased;
        _ = stop.notified() => return Ok(()),
        result = timeout(Duration::from_secs(30), connect(config, callback)) =>
            result.map_err(|_| "Connection timed out.")??,
    };
    session::drive(connection, transport, input, callback, stop).await
}

// Direct CredSSP/NTLM needs no secondary network requests.
struct Direct;

impl NetworkClient for Direct {
    async fn send(&mut self, _: &NetworkRequest) -> connector::ConnectorResult<Vec<u8>> {
        Err(connector::ConnectorError::general(
            "External authentication is unavailable",
        ))
    }
}

async fn connect(
    config: Config,
    callback: &mut Callback,
) -> Result<(connector::ConnectionResult, Transport), Failure> {
    let Config {
        host,
        port,
        username,
        domain,
        password,
        width,
        height,
        pin,
    } = config;
    let size = DesktopSize { width, height };
    if host.trim().is_empty() || port == 0 || !session::valid_size(size) {
        return Err("Check the host, port and desktop dimensions.".into());
    }
    callback(Event::Status("Connecting".into()));
    let tcp = TcpStream::connect((host.as_str(), port))
        .await
        .map_err(|_| "Could not reach this computer. Check the address, port and network.")?;
    let local = tcp
        .local_addr()
        .map_err(|_| "Cannot determine the local address.")?;
    let _ = tcp.set_nodelay(true);
    let settings = settings(size, username, domain, password);
    let mut connector = ClientConnector::new(settings, local);
    let mut cleartext = TokioFramed::new(tcp);
    let negotiation = ironrdp_tokio::connect_begin(&mut cleartext, &mut connector)
        .await
        .map_err(|_| "RDP negotiation failed. The server must support NLA.")?;
    let (tcp, leftover) = cleartext.into_inner();
    if !leftover.is_empty() {
        return Err("Unexpected data before the TLS handshake.".into());
    }
    callback(Event::Status("Verifying certificate".into()));
    let (encrypted, key) = tls::upgrade(tcp, &host, pin).await?;
    let upgraded = ironrdp_tokio::mark_as_upgraded(negotiation, &mut connector);
    if !connector.should_perform_credssp() {
        return Err("This server did not negotiate NLA.".into());
    }
    let mut transport = TokioFramed::new(encrypted);
    callback(Event::Status("Signing in".into()));
    let outcome = ironrdp_tokio::connect_finalize(
        upgraded,
        connector,
        &mut transport,
        &mut Direct,
        host.into(),
        key,
        None,
    )
    .await
    .map_err(|err| match err.kind() {
        connector::ConnectorErrorKind::AccessDenied => "The server denied access to this account.",
        connector::ConnectorErrorKind::Credssp(_) => {
            "NLA sign-in failed. Check your account, domain and password."
        }
        _ => "The server could not complete sign-in or desktop setup.",
    })?;
    let connected = outcome
        .into_connected()
        .map_err(|_| "Server redirection is not supported.")?;
    Ok((connected, transport))
}

fn settings(
    desktop_size: DesktopSize,
    username: String,
    domain: String,
    password: String,
) -> connector::Config {
    connector::Config {
        credentials: Credentials::UsernamePassword { username, password },
        domain: (!domain.is_empty()).then_some(domain),
        // NLA includes TLS. The separate TLS switch enables legacy graphical logon.
        enable_tls: false,
        enable_credssp: true,
        enable_standard_rdp_security: false,
        // The default X.224 request would send a username before TLS.
        request_data: Some(NegoRequestData::cookie("Rift".to_owned())),
        autologon: false,
        client_name: "Rift".to_owned(),
        platform: MajorPlatformType::OSX,
        client_dir: String::new(),
        client_build: 0,
        hardware_id: None,
        dig_product_id: String::new(),
        license_cache: None,
        connection_type: ConnectionType::Lan,
        compression_type: Some(CompressionType::Rdp61),
        multitransport_flags: None,
        desktop_size,
        desktop_scale_factor: 0,
        desktop_physical_size: None,
        desktop_orientation: None,
        device_scale_factor: None,
        monitor_layout: None,
        monitor_extended_layout: None,
        bitmap: None,
        support_dyn_vc_gfx_protocol: false,
        performance_flags: Default::default(),
        keyboard_type: KeyboardType::IBM_ENHANCED,
        keyboard_layout: 0,
        keyboard_subtype: 0,
        keyboard_functional_keys_count: 12,
        ime_file_name: String::new(),
        relative_mouse_input: false,
        enable_server_pointer: true,
        pointer_software_rendering: false,
        enable_audio_playback: false,
        enable_audio_capture: false,
        timezone_info: Default::default(),
        alternate_shell: String::new(),
        work_dir: String::new(),
        remote_application_mode: false,
        rail_support_level: RailSupportLevel::empty(),
    }
}
