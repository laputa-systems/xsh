use super::{RuntimeError, Span, constant_time_equal, hkdf_sha256_expand, hmac_sha256};
use crate::modules::random;
use p256::elliptic_curve::{
    PrimeField, hash2curve::{FromOkm, MapToCurve}, ops::ReduceNonZero,
    point::DecompressPoint, sec1::ToEncodedPoint, subtle::{Choice, ConditionallySelectable},
};
use p256::{AffinePoint, FieldElement, ProjectivePoint, PublicKey, Scalar};
use zeroize::Zeroizing;

pub(crate) struct Start {
    pub commit: Vec<u8>,
    pub state: Vec<u8>,
}

pub(crate) struct Keys {
    pub pmk: Vec<u8>,
    pub pmkid: Vec<u8>,
}

fn invalid(span: Span) -> RuntimeError {
    RuntimeError::new("crypto-sae-invalid", "invalid SAE group 19 input").with_span(span)
}

fn mac(key: &[u8], parts: &[&[u8]], span: Span) -> Result<Zeroizing<[u8; 32]>, RuntimeError> {
    let message = Zeroizing::new(parts.concat());
    let mut out = Zeroizing::new([0; 32]);
    out.copy_from_slice(hmac_sha256(key, &message, span)?.as_ref());
    Ok(out)
}

// IEEE 802.11-2020 §12.7.1.6.2 uses little-endian counters and bit lengths.
fn kdf_block(key: &[u8], index: u16, label: &[u8], context: &[u8], bits: u16, span: Span)
    -> Result<Zeroizing<[u8; 32]>, RuntimeError>
{
    mac(key, &[&index.to_le_bytes(), label, context, &bits.to_le_bytes()], span)
}

fn hash_to_element(password: &[u8], ssid: &[u8], addresses: &[u8], span: Span) -> Result<ProjectivePoint, RuntimeError> {
    let seed = mac(ssid, &[password], span)?;
    let mut pt = ProjectivePoint::IDENTITY;
    for info in [b"SAE Hash to Element u1 P1", b"SAE Hash to Element u2 P2"] {
        let value = Zeroizing::new(hkdf_sha256_expand(&seed[..], info, 48, span)?);
        let field = FieldElement::from_okm(value.as_slice().into());
        pt += field.map_to_curve();
    }
    let hash = mac(&[0; 32], &[addresses], span)?;
    Ok(pt * Scalar::reduce_nonzero_bytes((&*hash).into()))
}

fn hunt(password: &[u8], addresses: &[u8], span: Span) -> Result<ProjectivePoint, RuntimeError> {
    let prime = p256::U256::from_be_hex(FieldElement::MODULUS);
    use p256::elliptic_curve::bigint::Encoding;
    let mut found = Choice::from(0);
    let mut point = AffinePoint::IDENTITY;
    // §12.4.4.2.2 requires at least 40 trials independent of the first valid point.
    for counter in 1..=u8::MAX {
        let seed = mac(addresses, &[password, &[counter]], span)?;
        let x = kdf_block(&seed[..], 1, b"SAE Hunting and Pecking", &prime.to_be_bytes(), 256, span)?;
        let candidate = AffinePoint::decompress((&*x).into(), Choice::from(seed[31] & 1));
        point.conditional_assign(&candidate.unwrap_or(AffinePoint::IDENTITY), !found & candidate.is_some());
        found |= candidate.is_some();
        if counter >= 40 && bool::from(found) {
            return Ok(point.into());
        }
    }
    Err(invalid(span))
}

fn scalar(bytes: &[u8]) -> Option<Scalar> {
    let bytes: [u8; 32] = bytes.try_into().ok()?;
    let value = Option::<Scalar>::from(Scalar::from_repr(bytes.into()))?;
    (value != Scalar::ZERO && value != Scalar::ONE).then_some(value)
}

fn point(bytes: &[u8], span: Span) -> Result<ProjectivePoint, RuntimeError> {
    let mut encoded = Zeroizing::new([0; 65]);
    encoded[0] = 4;
    encoded[1..].copy_from_slice(bytes);
    PublicKey::from_sec1_bytes(&encoded[..]).map(|key| key.to_projective()).map_err(|_| invalid(span))
}

fn commit(pwe: ProjectivePoint, private: Scalar, mask: Scalar, span: Span) -> Result<Vec<u8>, RuntimeError> {
    let sum = private + mask;
    if sum == Scalar::ZERO || sum == Scalar::ONE || pwe == ProjectivePoint::IDENTITY {
        return Err(invalid(span));
    }
    let element = (-(pwe * mask)).to_affine().to_encoded_point(false);
    Ok([&sum.to_bytes()[..], &element.as_bytes()[1..]].concat())
}

pub(crate) fn start(password: &[u8], ssid: &[u8], local: &[u8], peer: &[u8], h2e: bool, span: Span)
    -> Result<Start, RuntimeError>
{
    if password.is_empty() || !(1..=32).contains(&ssid.len()) || local.len() != 6 || peer.len() != 6 || local == peer {
        return Err(invalid(span));
    }
    let addresses = [local.max(peer), local.min(peer)].concat();
    let pwe = if h2e {
        hash_to_element(password, ssid, &addresses, span)?
    } else {
        hunt(password, &addresses, span)?
    };
    loop {
        let entropy = Zeroizing::new(random::secure_bytes(64, span)?);
        let Some(private) = scalar(&entropy[..32]) else { continue };
        let Some(mask) = scalar(&entropy[32..]) else { continue };
        let commit = commit(pwe, private, mask, span)?;
        let state = [&entropy[..], &pwe.to_affine().to_encoded_point(false).as_bytes()[1..]].concat();
        return Ok(Start { commit, state });
    }
}

struct Exchange {
    own: Vec<u8>,
    context: [u8; 32],
    seed: Zeroizing<[u8; 32]>,
}

fn exchange(state: &[u8], peer: &[u8], span: Span) -> Result<Exchange, RuntimeError> {
    if state.len() != 128 || peer.len() != 96 {
        return Err(invalid(span));
    }
    let private = scalar(&state[..32]).ok_or_else(|| invalid(span))?;
    let mask = scalar(&state[32..64]).ok_or_else(|| invalid(span))?;
    let pwe = point(&state[64..], span)?;
    let own = commit(pwe, private, mask, span)?;
    if constant_time_equal(&own, peer) {
        return Err(invalid(span));
    }
    let peer_scalar = scalar(&peer[..32]).ok_or_else(|| invalid(span))?;
    let element = point(&peer[32..], span)?;
    let shared = ((pwe * peer_scalar + element) * private).to_affine();
    if shared == AffinePoint::IDENTITY {
        return Err(invalid(span));
    }
    let seed = mac(&[0; 32], &[&shared.to_encoded_point(false).as_bytes()[1..33]], span)?;
    Ok(Exchange { own, seed, context: (private + mask + peer_scalar).to_bytes().into() })
}

impl Exchange {
    fn key(&self, index: u16, span: Span) -> Result<Zeroizing<[u8; 32]>, RuntimeError> {
        kdf_block(&self.seed[..], index, b"SAE KCK and PMK", &self.context, 512, span)
    }

    fn tag(&self, sender: &[u8], receiver: &[u8], counter: i64, span: Span) -> Result<Zeroizing<[u8; 32]>, RuntimeError> {
        let counter = u16::try_from(counter).map_err(|_| invalid(span))?;
        mac(&self.key(1, span)?[..], &[&counter.to_le_bytes(), sender, receiver], span)
    }
}

pub(crate) fn confirm(state: &[u8], peer: &[u8], counter: i64, span: Span) -> Result<Vec<u8>, RuntimeError> {
    let session = exchange(state, peer, span)?;
    Ok(session.tag(&session.own, peer, counter, span)?.to_vec())
}

pub(crate) fn finish(state: &[u8], peer: &[u8], counter: i64, tag: &[u8], span: Span) -> Result<Keys, RuntimeError> {
    let session = exchange(state, peer, span)?;
    if tag.len() != 32 || !constant_time_equal(&session.tag(peer, &session.own, counter, span)?[..], tag) {
        return Err(RuntimeError::new("crypto-sae-confirm", "SAE confirmation failed").with_span(span));
    }
    Ok(Keys { pmk: session.key(2, span)?.to_vec(), pmkid: session.context[..16].to_vec() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::SourceId;
    use data_encoding::HEXLOWER as HEX;

    #[test]
    fn group_19_annex_j10() {
        let span = Span::at(SourceId::new(0), 0);
        let addresses = HEX.decode(b"a5d8aa958e3c4d3f2fffe387").unwrap();
        let pwe = hunt(b"mekmitasdigoat", &addresses, span).unwrap();
        let mut state = HEX.decode(concat!(
            "992465fd3daa3c60aa6565b7f62a2a7f2e12dd12f198faf4fbed89d7ff1ace94",
            "9507a90f777a044d6a0830b91ea3d5dd70bece44e1acffb86983b5e1bf9fb322",
        ).as_bytes()).unwrap();
        state.extend_from_slice(&pwe.to_affine().to_encoded_point(false).as_bytes()[1..]);
        let peer = HEX.decode(concat!(
            "591b96f3397fb945100848e7b550543b6720d88337ee93fc49fd6df7e08b5223",
            "e71b9bb048d3873f20556953a96c91536fd8ee6ca9b4a68a148b056a909be03e",
            "83ae208f60f8ef5537858074db06687032399862999b511e0a1552a5fea317c2",
        ).as_bytes()).unwrap();
        let session = exchange(&state, &peer, span).unwrap();
        assert_eq!(HEX.encode(&session.own), concat!(
            "2e2c0f0db52440ad146d967114ce005ce1eab0aa2c2e5c2871b774f6c2575c65",
            "d5ad9e00829707aa36ba8b859738fc961d08243505f47c035376d7ac4bc8d7b9",
            "5083bf43827d0fc31ed778dd3671fd21a46d1091d64b6f9a1e1272621325dbe1",
        ));
        assert_eq!(HEX.encode(&session.key(1, span).unwrap()[..]), "1e733f6d9bd53256287304338831b09a39406d121017073a5c30db36f36cb81a");
        assert_eq!(HEX.encode(&session.key(2, span).unwrap()[..]), "4e4dfab1a2dd8ac1a91790f953faaa452ae5c6873ab75b63605ba663f8a7fe59");
        assert_eq!(HEX.encode(&session.context[..16]), "8747a600eea3f9f22475df58ca1e5498");
    }

    #[test]
    fn group_19_h2e_password_element() {
        let span = Span::at(SourceId::new(0), 0);
        let addresses = HEX.decode(b"000b6bd9024600095b66ec1e").unwrap();
        let pwe = hash_to_element(b"mekmitasdigoatpsk4internet", b"byteme", &addresses, span).unwrap();
        assert_eq!(HEX.encode(&pwe.to_affine().to_encoded_point(false).as_bytes()[1..]), concat!(
            "c93049b9e64000f848201649e999f2b5c22dea69b5632c9df4d633b8aa1f6c1e",
            "73634e94b53d82e7383a8d258199d9dc1a5ee8269d060382ccbf33e614ff59a0",
        ));
    }
}
