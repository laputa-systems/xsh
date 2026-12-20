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
