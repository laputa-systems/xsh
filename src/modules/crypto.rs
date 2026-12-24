use crate::runtime::value::RuntimeError;
use crate::source::Span;
use graviola::Error as GraviolaError;
use graviola::hashing::{HashOutput, Sha256, hmac::Hmac};
use graviola::signing::eddsa::Ed25519VerifyingKey;

fn hmac_sha256_of(key: &[u8], message: &[u8], span: Span) -> Result<Hmac<Sha256>, RuntimeError> {
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-hmac-hardware", error.to_string()).with_span(span))?;
    let mut hmac = Hmac::new(key);
    hmac.update(message);
    Ok(hmac)
}

pub(crate) fn hmac_sha256(key: &[u8], message: &[u8], span: Span) -> Result<HashOutput, RuntimeError> {
    hmac_sha256_of(key, message, span).map(Hmac::finish)
}

pub(crate) fn hmac_sha256_verify(key: &[u8], message: &[u8], tag: &[u8], span: Span) -> Result<bool, RuntimeError> {
    hmac_sha256_of(key, message, span).map(|hmac| hmac.verify(tag).is_ok())
}

/// The most HMAC rounds one key derivation runs, a few seconds of work.
const PBKDF2_ROUNDS: u32 = 10_000_000;
const SHA256_BYTES: usize = 32;

/// Graviola's HMAC-SHA256 as the pseudorandom function of the `pbkdf2` crate.
#[derive(Clone)]
struct Prf(Hmac<Sha256>);

impl digest::common::KeySizeUser for Prf {
    type KeySize = digest::consts::U64;
}

impl digest::KeyInit for Prf {
    fn new(key: &digest::Key<Self>) -> Self {
        Self(Hmac::new(key))
    }

    fn new_from_slice(key: &[u8]) -> Result<Self, digest::InvalidLength> {
        Ok(Self(Hmac::new(key)))
    }
}

impl digest::Update for Prf {
    fn update(&mut self, data: &[u8]) {
        self.0.update(data);
    }
}

impl digest::OutputSizeUser for Prf {
    type OutputSize = digest::consts::U32;
}

impl digest::FixedOutput for Prf {
    fn finalize_into(self, out: &mut digest::Output<Self>) {
        out.copy_from_slice(self.0.finish().as_ref());
    }
}

pub(crate) fn pbkdf2_hmac_sha256(
    password: &[u8],
    salt: &[u8],
    iterations: i64,
    length: i64,
    span: Span,
) -> Result<Vec<u8>, RuntimeError> {
    let range = |message: String| RuntimeError::new("crypto-pbkdf2-range", message).with_span(span);
    let rounds = u32::try_from(iterations).ok().filter(|rounds| *rounds > 0)
        .ok_or_else(|| range(format!("iterations must be between 1 and {PBKDF2_ROUNDS}")))?;
    let length = usize::try_from(length).ok().filter(|length| *length > 0)
        .ok_or_else(|| range("length must be positive".into()))?;
    let total = u64::from(rounds).saturating_mul(length.div_ceil(SHA256_BYTES) as u64);
    if total > u64::from(PBKDF2_ROUNDS) {
        return Err(range(format!("iterations times 32-byte blocks is {total}, more than {PBKDF2_ROUNDS}")));
    }
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-hmac-hardware", error.to_string()).with_span(span))?;
    let mut key = vec![0; length];
    pbkdf2::pbkdf2::<Prf>(password, salt, rounds, &mut key)
        .map_err(|error| RuntimeError::new("crypto-pbkdf2-provider", error.to_string()).with_span(span))?;
    Ok(key)
}

pub(crate) fn ed25519_verify(
    message: &[u8],
    public_key: &[u8],
    signature: &[u8],
    span: Span,
) -> Result<bool, RuntimeError> {
    if public_key.len() != 32 {
        return Err(RuntimeError::new(
            "crypto-ed25519-public-key-length",
            "Ed25519 public key must be exactly 32 bytes",
        )
        .with_span(span));
    }
    if signature.len() != 64 {
        return Err(RuntimeError::new(
            "crypto-ed25519-signature-length",
            "Ed25519 signature must be exactly 64 bytes",
        )
        .with_span(span));
    }

    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-ed25519-hardware", error.to_string()).with_span(span))?;

    let key = Ed25519VerifyingKey::from_bytes(public_key).map_err(|error| match error {
        GraviolaError::NotOnCurve => RuntimeError::new(
            "crypto-ed25519-public-key",
            format!("invalid Ed25519 public key: {error}"),
        )
        .with_span(span),
        _ => RuntimeError::new(
            "crypto-ed25519-provider",
            format!("Ed25519 verification provider failed: {error}"),
        )
        .with_span(span),
    })?;

    match key.verify(signature, message) {
        Ok(()) => Ok(true),
        Err(GraviolaError::BadSignature) => Ok(false),
        Err(error) => Err(RuntimeError::new(
            "crypto-ed25519-provider",
            format!("Ed25519 verification provider failed: {error}"),
        )
        .with_span(span)),
    }
}
