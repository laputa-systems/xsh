pub(crate) mod sae;

use crate::runtime::value::RuntimeError;
use crate::source::Span;
use graviola::Error as GraviolaError;
use graviola::aead::{AesGcm, ChaCha20Poly1305, XChaCha20Poly1305};
use graviola::hashing::{HashOutput, Sha256, hmac::Hmac};
use graviola::key_agreement::p256 as p256_agreement;
use graviola::key_agreement::x25519 as x25519_agreement;
use graviola::signing::ecdsa::{P256, SigningKey, VerifyingKey};
use graviola::signing::eddsa::{Ed25519SigningKey, Ed25519VerifyingKey};
use graviola::signing::rsa::VerifyingKey as RsaVerifyingKey;
use hmac::{KeyInit, Mac};
use zeroize::Zeroizing;

type HmacSha1 = hmac::Hmac<sha1::Sha1>;

pub(crate) fn aes128_cmac(key: &[u8], message: &[u8], span: Span) -> Result<Vec<u8>, RuntimeError> {
    use cmac::Mac;
    let mut mac = cmac::Cmac::<aes_cmac::Aes128>::new_from_slice(key).map_err(|_| {
        RuntimeError::new("crypto-aes128-key-length", "AES-128 CMAC key must be 16 bytes").with_span(span)
    })?;
    mac.update(message);
    Ok(mac.finalize().into_bytes().to_vec())
}

pub(crate) fn constant_time_equal(a: &[u8], b: &[u8]) -> bool {
    ctutils::CtEq::ct_eq(a, b).into()
}

fn hmac_sha1_of(key: &[u8], message: &[u8], span: Span) -> Result<HmacSha1, RuntimeError> {
    let mut mac = HmacSha1::new_from_slice(key)
        .map_err(|_| RuntimeError::new("crypto-hmac-provider", "invalid HMAC key length").with_span(span))?;
    mac.update(message);
    Ok(mac)
}

pub(crate) fn hmac_sha1(key: &[u8], message: &[u8], span: Span) -> Result<Vec<u8>, RuntimeError> {
    hmac_sha1_of(key, message, span).map(|mac| mac.finalize().into_bytes().to_vec())
}

pub(crate) fn hmac_sha1_128_verify(key: &[u8], message: &[u8], tag: &[u8], span: Span) -> Result<bool, RuntimeError> {
    Ok(tag.len() == 16 && hmac_sha1_of(key, message, span)?.verify_truncated_left(tag).is_ok())
}

pub(crate) fn aes128_key_unwrap(key: &[u8], wrapped: &[u8], span: Span) -> Result<Vec<u8>, RuntimeError> {
    let cipher = aes_kw::KwAes128::new_from_slice(key).map_err(|_| {
        RuntimeError::new("crypto-aes128-key-length", "AES-128 wrapping key must be 16 bytes").with_span(span)
    })?;
    if wrapped.len() < 24 || !wrapped.len().is_multiple_of(aes_kw::IV_LEN) {
        return Err(RuntimeError::new(
            "crypto-aes128-wrapped-length",
            "RFC 3394 wrapped input must be at least 24 bytes and a multiple of 8 bytes",
        ).with_span(span));
    }
    let mut plaintext = vec![0; wrapped.len() - aes_kw::IV_LEN];
    cipher.unwrap_key(wrapped, &mut plaintext).map_err(|_| {
        RuntimeError::new("crypto-aes128-integrity", "AES key unwrap integrity check failed").with_span(span)
    })?;
    Ok(plaintext)
}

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

fn pbkdf2_bounds(
    iterations: i64,
    length: i64,
    block_bytes: usize,
    span: Span,
) -> Result<(u32, usize), RuntimeError> {
    let range = |message: String| RuntimeError::new("crypto-pbkdf2-range", message).with_span(span);
    let rounds = u32::try_from(iterations).ok().filter(|rounds| *rounds > 0)
        .ok_or_else(|| range(format!("iterations must be between 1 and {PBKDF2_ROUNDS}")))?;
    let length = usize::try_from(length).ok().filter(|length| *length > 0)
        .ok_or_else(|| range("length must be positive".into()))?;
    let total = u64::from(rounds).saturating_mul(length.div_ceil(block_bytes) as u64);
    if total > u64::from(PBKDF2_ROUNDS) {
        return Err(range(format!("iterations times {block_bytes}-byte blocks is {total}, more than {PBKDF2_ROUNDS}")));
    }
    Ok((rounds, length))
}

pub(crate) fn pbkdf2_hmac_sha1(
    password: &[u8],
    salt: &[u8],
    iterations: i64,
    length: i64,
    span: Span,
) -> Result<Vec<u8>, RuntimeError> {
    let (rounds, length) = pbkdf2_bounds(iterations, length, 20, span)?;
    let mut key = vec![0; length];
    pbkdf2::pbkdf2::<HmacSha1>(password, salt, rounds, &mut key)
        .map_err(|error| RuntimeError::new("crypto-pbkdf2-provider", error.to_string()).with_span(span))?;
    Ok(key)
}

pub(crate) fn pbkdf2_hmac_sha256(
    password: &[u8],
    salt: &[u8],
    iterations: i64,
    length: i64,
    span: Span,
) -> Result<Vec<u8>, RuntimeError> {
    let (rounds, length) = pbkdf2_bounds(iterations, length, 32, span)?;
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

/// The Ed25519 signing key of a 32-byte RFC 8032 seed.
fn ed25519_signing_key(secret: &[u8], operation: &str, span: Span) -> Result<Ed25519SigningKey, RuntimeError> {
    if secret.len() != 32 {
        return Err(RuntimeError::new(
            "crypto-ed25519-secret-length",
            format!("{operation}: Ed25519 seed must be exactly 32 bytes"),
        )
        .with_span(span));
    }
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-ed25519-hardware", error.to_string()).with_span(span))?;
    Ed25519SigningKey::from_bytes(secret).map_err(|error| match error {
        GraviolaError::WrongLength => RuntimeError::new(
            "crypto-ed25519-secret-length",
            format!("{operation}: Ed25519 seed must be exactly 32 bytes"),
        )
        .with_span(span),
        _ => RuntimeError::new(
            "crypto-ed25519-provider",
            format!("{operation}: Ed25519 signing provider failed: {error}"),
        )
        .with_span(span),
    })
}

/// The 32-byte RFC 8032 public key of a 32-byte Ed25519 seed.
pub(crate) fn ed25519_public(secret: &[u8], span: Span) -> Result<Vec<u8>, RuntimeError> {
    let key = ed25519_signing_key(secret, "crypto.ed25519_public", span)?;
    Ok(key.public_key().as_bytes().to_vec())
}

/// A detached 64-byte RFC 8032 Ed25519 signature of `message` under a 32-byte seed.
pub(crate) fn ed25519_sign(secret: &[u8], message: &[u8], span: Span) -> Result<Vec<u8>, RuntimeError> {
    let key = ed25519_signing_key(secret, "crypto.ed25519_sign", span)?;
    Ok(key.sign(message).to_vec())
}

fn p256_secret(secret: &[u8], operation: &str, span: Span) -> Result<p256_agreement::StaticPrivateKey, RuntimeError> {
    if secret.len() != 32 {
        return Err(RuntimeError::new(
            "crypto-p256-secret-length",
            format!("{operation}: P-256 secret key must be exactly 32 bytes"),
        )
        .with_span(span));
    }
    p256_agreement::StaticPrivateKey::from_bytes(secret).map_err(|error| {
        RuntimeError::new(
            "crypto-p256-secret",
            format!("{operation}: invalid P-256 secret key: {error}"),
        )
        .with_span(span)
    })
}

fn p256_public_key(public_key: &[u8], operation: &str, span: Span) -> Result<VerifyingKey<P256>, RuntimeError> {
    if public_key.len() != 65 || public_key.first() != Some(&0x04) {
        return Err(RuntimeError::new(
            "crypto-p256-public-key",
            format!("{operation}: P-256 public key must be a 65-byte X9.62 uncompressed point"),
        )
        .with_span(span));
    }
    VerifyingKey::<P256>::from_x962_uncompressed(public_key).map_err(|error| {
        RuntimeError::new(
            "crypto-p256-public-key",
            format!("{operation}: invalid P-256 public key: {error}"),
        )
        .with_span(span)
    })
}

/// The 65-byte X9.62 uncompressed public point of a 32-byte P-256 secret scalar.
pub(crate) fn p256_public(secret: &[u8], span: Span) -> Result<Vec<u8>, RuntimeError> {
    let secret = p256_secret(secret, "crypto.p256_public", span)?;
    Ok(secret.public_key_uncompressed().to_vec())
}

/// An ASN.1 DER ECDSA P-256 signature over SHA-256 of `message`.
///
/// Graviola signs with RFC 6979 and the section 3.6 additional randomness;
/// the signature is not normalised to low-S.
pub(crate) fn p256_ecdsa_sign(secret: &[u8], message: &[u8], span: Span) -> Result<Vec<u8>, RuntimeError> {
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-p256-hardware", error.to_string()).with_span(span))?;
    let private_key = p256_secret(secret, "crypto.p256_ecdsa_sign", span)?;
    let key = SigningKey::<P256> { private_key };
    let mut signature = [0u8; 80];
    let der = key.sign_asn1::<Sha256>(&[message], &mut signature).map_err(|error| match error {
        GraviolaError::OutOfRange | GraviolaError::WrongLength => RuntimeError::new(
            "crypto-p256-signature-length",
            format!("crypto.p256_ecdsa_sign: signature buffer too small: {error}"),
        )
        .with_span(span),
        _ => RuntimeError::new(
            "crypto-p256-provider",
            format!("crypto.p256_ecdsa_sign: signing provider failed: {error}"),
        )
        .with_span(span),
    })?;
    Ok(der.to_vec())
}

/// Whether `signature` is a valid ASN.1 DER ECDSA P-256 signature over SHA-256 of `message`.
pub(crate) fn p256_ecdsa_verify(
    public_key: &[u8],
    message: &[u8],
    signature: &[u8],
    span: Span,
) -> Result<bool, RuntimeError> {
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-p256-hardware", error.to_string()).with_span(span))?;
    let key = p256_public_key(public_key, "crypto.p256_ecdsa_verify", span)?;
    match key.verify_asn1::<Sha256>(&[message], signature) {
        Ok(()) => Ok(true),
        Err(GraviolaError::BadSignature) => Ok(false),
        Err(error) => Err(RuntimeError::new(
            "crypto-p256-provider",
            format!("crypto.p256_ecdsa_verify: verification provider failed: {error}"),
        )
        .with_span(span)),
    }
}

/// The 32-byte P-256 ECDH shared secret of a secret scalar and a peer's public point.
pub(crate) fn p256_ecdh(secret: &[u8], peer_public: &[u8], span: Span) -> Result<Vec<u8>, RuntimeError> {
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-p256-hardware", error.to_string()).with_span(span))?;
    if secret.len() != 32 {
        return Err(RuntimeError::new(
            "crypto-p256-secret-length",
            "crypto.p256_ecdh: P-256 secret key must be exactly 32 bytes",
        )
        .with_span(span));
    }
    if peer_public.len() != 65 || peer_public.first() != Some(&0x04) {
        return Err(RuntimeError::new(
            "crypto-p256-public-key",
            "crypto.p256_ecdh: P-256 public key must be a 65-byte X9.62 uncompressed point",
        )
        .with_span(span));
    }
    let secret = p256_agreement::StaticPrivateKey::from_bytes(secret).map_err(|error| {
        RuntimeError::new(
            "crypto-p256-secret",
            format!("crypto.p256_ecdh: invalid P-256 secret key: {error}"),
        )
        .with_span(span)
    })?;
    let peer = p256_agreement::PublicKey::from_x962_uncompressed(peer_public).map_err(|error| {
        RuntimeError::new(
            "crypto-p256-public-key",
            format!("crypto.p256_ecdh: invalid P-256 public key: {error}"),
        )
        .with_span(span)
    })?;
    let shared = secret.diffie_hellman(&peer).map_err(|error| {
        RuntimeError::new(
            "crypto-p256-provider",
            format!("crypto.p256_ecdh: key agreement provider failed: {error}"),
        )
        .with_span(span)
    })?;
    Ok(shared.0.to_vec())
}

/// The 32-byte RFC 7748 X25519 public key of a 32-byte secret scalar.
pub(crate) fn x25519_public(secret: &[u8], span: Span) -> Result<Vec<u8>, RuntimeError> {
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-x25519-hardware", error.to_string()).with_span(span))?;
    let secret = x25519_secret(secret, "crypto.x25519_public", span)?;
    Ok(secret.public_key().as_bytes().to_vec())
}

/// The 32-byte RFC 7748 X25519 shared secret of a secret scalar and a peer's public key.
pub(crate) fn x25519_shared(secret: &[u8], peer_public: &[u8], span: Span) -> Result<Vec<u8>, RuntimeError> {
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-x25519-hardware", error.to_string()).with_span(span))?;
    let secret = x25519_secret(secret, "crypto.x25519_shared", span)?;
    if peer_public.len() != 32 {
        return Err(RuntimeError::new(
            "crypto-x25519-public-key-length",
            "crypto.x25519_shared: X25519 public key must be exactly 32 bytes",
        )
        .with_span(span));
    }
    let peer = x25519_agreement::PublicKey::try_from_slice(peer_public).map_err(|error| {
        RuntimeError::new(
            "crypto-x25519-public-key",
            format!("crypto.x25519_shared: invalid X25519 public key: {error}"),
        )
        .with_span(span)
    })?;
    let shared = secret.diffie_hellman(&peer).map_err(|error| match error {
        GraviolaError::NotOnCurve => RuntimeError::new(
            "crypto-x25519-public-key",
            "crypto.x25519_shared: X25519 public key is a low-order point and gives the all-zero shared secret",
        )
        .with_span(span),
        _ => RuntimeError::new(
            "crypto-x25519-provider",
            format!("crypto.x25519_shared: key agreement provider failed: {error}"),
        )
        .with_span(span),
    })?;
    Ok(shared.as_bytes().to_vec())
}

fn x25519_secret(secret: &[u8], operation: &str, span: Span) -> Result<x25519_agreement::StaticPrivateKey, RuntimeError> {
    if secret.len() != 32 {
        return Err(RuntimeError::new(
            "crypto-x25519-secret-length",
            format!("{operation}: X25519 secret key must be exactly 32 bytes"),
        )
        .with_span(span));
    }
    x25519_agreement::StaticPrivateKey::try_from_slice(secret).map_err(|error| {
        RuntimeError::new(
            "crypto-x25519-secret",
            format!("{operation}: invalid X25519 secret key: {error}"),
        )
        .with_span(span)
    })
}

fn chacha20poly1305_key(key: &[u8], operation: &str, span: Span) -> Result<[u8; 32], RuntimeError> {
    if key.len() != 32 {
        return Err(RuntimeError::new(
            "crypto-chacha20poly1305-key-length",
            format!("{operation}: ChaCha20-Poly1305 key must be exactly 32 bytes"),
        )
        .with_span(span));
    }
    let mut fixed = [0u8; 32];
    fixed.copy_from_slice(key);
    Ok(fixed)
}

fn chacha20poly1305_nonce<const N: usize>(nonce: &[u8], operation: &str, span: Span) -> Result<[u8; N], RuntimeError> {
    if nonce.len() != N {
        return Err(RuntimeError::new(
            "crypto-chacha20poly1305-nonce-length",
            format!("{operation}: ChaCha20-Poly1305 nonce must be exactly {N} bytes"),
        )
        .with_span(span));
    }
    let mut fixed = [0u8; N];
    fixed.copy_from_slice(nonce);
    Ok(fixed)
}

/// ChaCha20-Poly1305 sealing: returns the ciphertext followed by its 16-byte tag.
pub(crate) fn chacha20poly1305_seal(
    key: &[u8],
    nonce: &[u8],
    aad: &[u8],
    plaintext: &[u8],
    span: Span,
) -> Result<Vec<u8>, RuntimeError> {
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-chacha20poly1305-hardware", error.to_string()).with_span(span))?;
    let key = chacha20poly1305_key(key, "crypto.chacha20poly1305_seal", span)?;
    let nonce = chacha20poly1305_nonce::<12>(nonce, "crypto.chacha20poly1305_seal", span)?;
    let cipher = ChaCha20Poly1305::new(key);
    let mut output = vec![0u8; plaintext.len() + 16];
    let (body, tag) = output.split_at_mut(plaintext.len());
    body.copy_from_slice(plaintext);
    let mut tag_out = [0u8; 16];
    cipher.encrypt(&nonce, aad, body, &mut tag_out);
    tag.copy_from_slice(&tag_out);
    Ok(output)
}

/// ChaCha20-Poly1305 opening: returns the plaintext, or `None` when the tag does
/// not authenticate the ciphertext and associated data.
pub(crate) fn chacha20poly1305_open(
    key: &[u8],
    nonce: &[u8],
    aad: &[u8],
    sealed: &[u8],
    span: Span,
) -> Result<Option<Vec<u8>>, RuntimeError> {
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-chacha20poly1305-hardware", error.to_string()).with_span(span))?;
    let key = chacha20poly1305_key(key, "crypto.chacha20poly1305_open", span)?;
    let nonce = chacha20poly1305_nonce::<12>(nonce, "crypto.chacha20poly1305_open", span)?;
    if sealed.len() < 16 {
        return Err(RuntimeError::new(
            "crypto-chacha20poly1305-length",
            "crypto.chacha20poly1305_open: sealed data must hold at least the 16-byte tag",
        )
        .with_span(span));
    }
    let (body, tag) = sealed.split_at(sealed.len() - 16);
    let mut plaintext = body.to_vec();
    let cipher = ChaCha20Poly1305::new(key);
    match cipher.decrypt(&nonce, aad, &mut plaintext, tag) {
        Ok(()) => Ok(Some(plaintext)),
        Err(GraviolaError::DecryptFailed) => Ok(None),
        Err(error) => Err(RuntimeError::new(
            "crypto-chacha20poly1305-provider",
            format!("crypto.chacha20poly1305_open: decryption provider failed: {error}"),
        )
        .with_span(span)),
    }
}

/// XChaCha20-Poly1305 sealing: returns the ciphertext followed by its 16-byte tag.
pub(crate) fn xchacha20poly1305_seal(
    key: &[u8],
    nonce: &[u8],
    aad: &[u8],
    plaintext: &[u8],
    span: Span,
) -> Result<Vec<u8>, RuntimeError> {
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-chacha20poly1305-hardware", error.to_string()).with_span(span))?;
    let key = chacha20poly1305_key(key, "crypto.xchacha20poly1305_seal", span)?;
    let nonce = chacha20poly1305_nonce::<24>(nonce, "crypto.xchacha20poly1305_seal", span)?;
    let cipher = XChaCha20Poly1305::new(key);
    let mut output = vec![0u8; plaintext.len() + 16];
    let (body, tag) = output.split_at_mut(plaintext.len());
    body.copy_from_slice(plaintext);
    let mut tag_out = [0u8; 16];
    cipher.encrypt(&nonce, aad, body, &mut tag_out);
    tag.copy_from_slice(&tag_out);
    Ok(output)
}

/// XChaCha20-Poly1305 opening: returns the plaintext, or `None` when the tag does
/// not authenticate the ciphertext and associated data.
pub(crate) fn xchacha20poly1305_open(
    key: &[u8],
    nonce: &[u8],
    aad: &[u8],
    sealed: &[u8],
    span: Span,
) -> Result<Option<Vec<u8>>, RuntimeError> {
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-chacha20poly1305-hardware", error.to_string()).with_span(span))?;
    let key = chacha20poly1305_key(key, "crypto.xchacha20poly1305_open", span)?;
    let nonce = chacha20poly1305_nonce::<24>(nonce, "crypto.xchacha20poly1305_open", span)?;
    if sealed.len() < 16 {
        return Err(RuntimeError::new(
            "crypto-chacha20poly1305-length",
            "crypto.xchacha20poly1305_open: sealed data must hold at least the 16-byte tag",
        )
        .with_span(span));
    }
    let (body, tag) = sealed.split_at(sealed.len() - 16);
    let mut plaintext = body.to_vec();
    let cipher = XChaCha20Poly1305::new(key);
    match cipher.decrypt(&nonce, aad, &mut plaintext, tag) {
        Ok(()) => Ok(Some(plaintext)),
        Err(GraviolaError::DecryptFailed) => Ok(None),
        Err(error) => Err(RuntimeError::new(
            "crypto-chacha20poly1305-provider",
            format!("crypto.xchacha20poly1305_open: decryption provider failed: {error}"),
        )
        .with_span(span)),
    }
}

fn aes128_gcm_key<'a>(
    key: &'a [u8],
    nonce: &[u8],
    operation: &str,
    span: Span,
) -> Result<([u8; 12], AesGcm), RuntimeError> {
    if key.len() != 16 {
        return Err(RuntimeError::new(
            "crypto-aes-gcm-key-length",
            format!("{operation}: AES-128-GCM key must be exactly 16 bytes"),
        )
        .with_span(span));
    }
    if nonce.len() != 12 {
        return Err(RuntimeError::new(
            "crypto-aes-gcm-nonce-length",
            format!("{operation}: AES-GCM nonce must be exactly 12 bytes"),
        )
        .with_span(span));
    }
    let mut fixed = [0u8; 12];
    fixed.copy_from_slice(nonce);
    Ok((fixed, AesGcm::new(key)))
}

/// AES-128-GCM sealing: returns the ciphertext followed by its 16-byte tag.
pub(crate) fn aes128_gcm_seal(
    key: &[u8],
    nonce: &[u8],
    aad: &[u8],
    plaintext: &[u8],
    span: Span,
) -> Result<Vec<u8>, RuntimeError> {
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-aes-gcm-hardware", error.to_string()).with_span(span))?;
    let (nonce, cipher) = aes128_gcm_key(key, nonce, "crypto.aes128_gcm_seal", span)?;
    let mut output = vec![0u8; plaintext.len() + 16];
    let (body, tag) = output.split_at_mut(plaintext.len());
    body.copy_from_slice(plaintext);
    let mut tag_out = [0u8; 16];
    cipher.encrypt(&nonce, aad, body, &mut tag_out);
    tag.copy_from_slice(&tag_out);
    Ok(output)
}

/// AES-128-GCM opening: returns the plaintext, or `None` when the tag does
/// not authenticate the ciphertext and associated data.
pub(crate) fn aes128_gcm_open(
    key: &[u8],
    nonce: &[u8],
    aad: &[u8],
    sealed: &[u8],
    span: Span,
) -> Result<Option<Vec<u8>>, RuntimeError> {
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-aes-gcm-hardware", error.to_string()).with_span(span))?;
    let (nonce, cipher) = aes128_gcm_key(key, nonce, "crypto.aes128_gcm_open", span)?;
    if sealed.len() < 16 {
        return Err(RuntimeError::new(
            "crypto-aes-gcm-length",
            "crypto.aes128_gcm_open: sealed data must hold at least the 16-byte tag",
        )
        .with_span(span));
    }
    let (body, tag) = sealed.split_at(sealed.len() - 16);
    let mut plaintext = body.to_vec();
    match cipher.decrypt(&nonce, aad, &mut plaintext, tag) {
        Ok(()) => Ok(Some(plaintext)),
        Err(GraviolaError::DecryptFailed) => Ok(None),
        Err(error) => Err(RuntimeError::new(
            "crypto-aes-gcm-provider",
            format!("crypto.aes128_gcm_open: decryption provider failed: {error}"),
        )
        .with_span(span)),
    }
}

/// RFC 5869 HKDF-SHA256 extract: the 32-byte pseudorandom key of `salt` and `ikm`.
pub(crate) fn hkdf_sha256_extract(salt: &[u8], ikm: &[u8], span: Span) -> Result<Vec<u8>, RuntimeError> {
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-hkdf-hardware", error.to_string()).with_span(span))?;
    let mut extract = Hmac::<Sha256>::new(salt);
    extract.update(ikm);
    Ok(extract.finish().as_ref().to_vec())
}

/// RFC 5869 HKDF-SHA256 expand: `length` bytes derived from the pseudorandom key.
pub(crate) fn hkdf_sha256_expand(prk: &[u8], info: &[u8], length: i64, span: Span) -> Result<Vec<u8>, RuntimeError> {
    const MAX_LENGTH: i64 = 255 * 32;
    if prk.is_empty() {
        return Err(RuntimeError::new(
            "crypto-hkdf-key-length",
            "crypto.hkdf_sha256_expand: pseudorandom key must not be empty",
        )
        .with_span(span));
    }
    let Ok(length) = usize::try_from(length) else {
        return Err(RuntimeError::new(
            "crypto-hkdf-length",
            format!("crypto.hkdf_sha256_expand: length must be between 1 and {MAX_LENGTH}"),
        )
        .with_span(span));
    };
    if length == 0 || length as i64 > MAX_LENGTH {
        return Err(RuntimeError::new(
            "crypto-hkdf-length",
            format!("crypto.hkdf_sha256_expand: length must be between 1 and {MAX_LENGTH}"),
        )
        .with_span(span));
    }
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-hkdf-hardware", error.to_string()).with_span(span))?;
    let mut output = Vec::with_capacity(length);
    let mut previous = Zeroizing::new(Vec::new());
    let mut counter = 1u8;
    while output.len() < length {
        let mut expand = Hmac::<Sha256>::new(prk);
        expand.update(previous.as_slice());
        expand.update(info);
        expand.update([counter]);
        previous = Zeroizing::new(expand.finish().as_ref().to_vec());
        let take = (length - output.len()).min(previous.len());
        output.extend_from_slice(&previous[..take]);
        counter = counter.wrapping_add(1);
    }
    Ok(output)
}

/// RSA PKCS#1 v1.5 SHA-256 verification against a PKCS#1 DER public key.
pub(crate) fn rsa_verify_pkcs1_sha256(
    public_key: &[u8],
    message: &[u8],
    signature: &[u8],
    span: Span,
) -> Result<bool, RuntimeError> {
    graviola_cpu::require().map_err(|error| RuntimeError::new("crypto-rsa-hardware", error.to_string()).with_span(span))?;
    let key = RsaVerifyingKey::from_pkcs1_der(public_key).map_err(|error| {
        RuntimeError::new(
            "crypto-rsa-public-key",
            format!("crypto.rsa_verify_pkcs1_sha256: invalid PKCS#1 RSA public key: {error}"),
        )
        .with_span(span)
    })?;
    match key.verify_pkcs1_sha256(signature, message) {
        Ok(()) => Ok(true),
        Err(GraviolaError::BadSignature) => Ok(false),
        Err(error) => Err(RuntimeError::new(
            "crypto-rsa-provider",
            format!("crypto.rsa_verify_pkcs1_sha256: verification provider failed: {error}"),
        )
        .with_span(span)),
    }
}
