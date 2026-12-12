//! The certificate decision is made before CredSSP. A retry trusts exactly
//! one leaf, even when a different leaf would pass platform validation.
use std::sync::{Arc, OnceLock};

use rustls_platform_verifier::Verifier;
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::client::danger::{
    HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier,
};
use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use tokio_rustls::rustls::{self, DigitallySignedStruct, Error, SignatureScheme};
use x509_cert::der::Decode;

use crate::Failure;

#[derive(Debug)]
struct Trust {
    platform: Verifier,
    pin: Option<String>,
    rejected: OnceLock<String>,
}

fn fingerprint(cert: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut digest = String::with_capacity(64);
    for byte in Sha256::digest(cert) {
        write!(digest, "{byte:02X}").expect("writing to a String cannot fail");
    }
    digest
}

impl ServerCertVerifier for Trust {
    fn verify_server_cert(
        &self,
        leaf: &CertificateDer<'_>,
        chain: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let result = if let Some(expected) = &self.pin {
            if expected.eq_ignore_ascii_case(&fingerprint(leaf)) {
                Ok(ServerCertVerified::assertion())
            } else {
                Err(Error::InvalidCertificate(
                    rustls::CertificateError::ApplicationVerificationFailure,
                ))
            }
        } else {
            self.platform
                .verify_server_cert(leaf, chain, name, ocsp, now)
        };

        // A rejected handshake never continues. The UI can offer a fresh
        // connection after the user verifies the fingerprint independently.
        if result.is_err() {
            let _ = self.rejected.set(fingerprint(leaf));
        }
        result
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.platform
            .verify_tls12_signature(message, cert, signature)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.platform
            .verify_tls13_signature(message, cert, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.platform.supported_verify_schemes()
    }
}

pub(super) async fn upgrade(
    tcp: TcpStream,
    host: &str,
    pin: Option<String>,
) -> Result<(TlsStream<TcpStream>, Vec<u8>), Failure> {
    let name = ServerName::try_from(host.to_owned()).map_err(|_| "Invalid host name.")?;
    #[allow(
        deprecated,
        reason = "The compact ring backend supports classical TLS only"
    )]
    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let builder = rustls::ClientConfig::builder_with_provider(crypto)
        .with_safe_default_protocol_versions()
        .map_err(|_| "TLS configuration failed.")?;
    let verifier = Arc::new(Trust {
        platform: Verifier::new(builder.crypto_provider().clone())
            .map_err(|_| "Could not load system trust settings.")?,
        pin,
        rejected: OnceLock::new(),
    });
    let config = builder
        .dangerous()
        .with_custom_certificate_verifier(verifier.clone())
        .with_no_client_auth();
    let stream = tokio_rustls::TlsConnector::from(Arc::new(config))
        .connect(name, tcp)
        .await
        .map_err(|_| match verifier.rejected.get() {
            Some(hash) => Failure::Certificate(hash.clone()),
            None => Failure::Message("The TLS handshake failed."),
        })?;
    let leaf = stream
        .get_ref()
        .1
        .peer_certificates()
        .and_then(|chain| chain.first())
        .ok_or("Missing server certificate.")?;
    let cert = x509_cert::Certificate::from_der(leaf).map_err(|_| "Invalid server certificate.")?;
    let key = cert
        .tbs_certificate()
        .subject_public_key_info()
        .subject_public_key
        .as_bytes()
        .ok_or("Invalid public key.")?
        .to_vec();
    Ok((stream, key))
}
