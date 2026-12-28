## P-256 ECDSA/ECDH, AES-128-GCM, HKDF-SHA256 and RSA PKCS#1 SHA-256 over Graviola.

pure from_b64(text: Str) -> Result[Bytes] {
  text.base64_decode()
}

# RFC 6979 A.2.5 P-256 key and its public point, and its deterministic
# signature of "sample" (Graviola adds section 3.6 randomness, so the call
# only has to verify against it).
pure p256_secret() -> Result[Bytes] { from_b64("ya+p2EW6dRZrXCFXZ7HWk05Qw9s26JsSe4piKxIPZyE=") }
pure p256_public_key() -> Result[Bytes] { from_b64("BGD+1LolWp0xyWHrdMY1bWjASbiSO2H6bOZpYi5g8p+2eQP+EAi4vJmkGunpVii8ZPLxsgwtfp9Rd6PClNRGIpk=") }
pure p256_rfc6979_signature() -> Result[Bytes] { from_b64("MEYCIQDv1IsqrLao/RFA3ZzUXoHWnSyHe1aq+ZHDTQ6oTq83FgIhAPfLHJQtZXxB1DbHobbin2Xz6QDbua/0Bk3Eqy+EOs2o") }

# RFC 5903 section 8.1 P-256 ECDH pair and their shared secret.
pure ecdh_initiator_secret() -> Result[Bytes] { from_b64("yI8B9RDZrD9wopLaojFt5UTpqriv6EBJxiqcV4YtFDM=") }
pure ecdh_responder_secret() -> Result[Bytes] { from_b64("xu+cXXiuASoBEWSss5fOIIhoXY8Gv5vgsoOrRkdr7lM=") }
pure ecdh_initiator_public() -> Result[Bytes] { from_b64("BNrQtlOUIhz5sFHh/spXh9CY3+Y3/JC575RdDDdyWBGAUnGgRhzbglLWHxxFb6PlmrH0WzOsz19YOJ4Fd7iZC7M=") }
pure ecdh_responder_public() -> Result[Bytes] { from_b64("BNEt+1KJyNT4Egi3AnA5jDQilpcKC8y3THNvx1VElL9jVvvzyjZswj6BV4VME8WNaqwj8Eatow+DU+dPMwOYcqs=") }
pure ecdh_shared() -> Result[Bytes] { from_b64("1oQPa0L27a/RMRbg4SVlIC/vjp7Ofc4DgSRk0EuUQt4=") }

pure hkdf_ikm() -> Result[Bytes] { from_b64("CwsLCwsLCwsLCwsLCwsLCwsLCwsLCw==") }
pure hkdf_salt() -> Result[Bytes] { from_b64("AAECAwQFBgcICQoLDA==") }
pure hkdf_info() -> Result[Bytes] { from_b64("8PHy8/T19vf4+Q==") }
pure hkdf_prk() -> Result[Bytes] { from_b64("B3cJNiwuMt8N3D8NxHu6Y5C2xzu1D5wxIuyEStfCs+U=") }
pure hkdf_okm() -> Result[Bytes] { from_b64("PLJfJfqs1XqQQ09k0DYvKi0tCpDPGlpMXbAtVuzExb80AHII1biHGFhl") }

pure rsa_public_key() -> Result[Bytes] { from_b64("MIIBCgKCAQEA15986ehmBsYJmMG37ywMkSrxiMd8/8s7XGWyBpUgkMbTIoIxinLie91wSSGurDS9ZNf03L58dkYGrS367/etyDYfeYeeApSTvWDqIZtXUp+FQ+DVN7v8nhEZLEubVBhQFbhW4OIwvNMqwxg0IJExIQFr6VaMe9SGvJuBeulVzdPcD3myDsNvPTP5NqhdoHUO17WrFqtxOn27pzedJFKEGrlsFzt24SBcpNV+ykNx4dVO87QkLP4ZyxdeXqtTX4ZOZWKiGpqxln7r/Fr1+n0S6EsW0JxqGB7T1qmUHsjiOqd64BUUdpAdn9Co6T7n3qqkO250gW45aonIMyYnAjUt4QIDAQAB") }
pure rsa_key_signature() -> Result[Bytes] { from_b64("T9g13b94ekQeBRx6jvyRVkfGXDfaQb9iyjpOVa36DSVzVhhufUKK+ABR1M1Rt4W2jFf2/+vO4+aRKjqxOyMYAQt7Cc1dF33g3ibBcQjd+MqfBrDCkUui/0mzyl5oK7d7bbBovOc5UvtH4P6QBljVJXOvPoylypHM97+zYPe95SHyzWlMOMmW/AyNBjwAj2k73+a1IBnoqP3dRgQknPCBke88vQAGMLIDxlyq+GmTlDKZDmpdcuZ1rU5H1AD/PzYW/BVvlSfkaUOVP57MUL6uTucggMIDuRMLd/O42AY4LpOdCFtvPjZYRFImRqJvJSRRCp6lyXeWgjFE1Tc1LVSBMA==") }

test test_crypto_p256_public_and_ecdh_match_rfc_vectors {
  assert crypto.p256_public(p256_secret()?)?.hex() == p256_public_key()?.hex()
  assert crypto.p256_public(ecdh_initiator_secret()?)?.hex() == ecdh_initiator_public()?.hex()
  assert crypto.p256_public(ecdh_responder_secret()?)?.hex() == ecdh_responder_public()?.hex()
  assert crypto.p256_ecdh(ecdh_initiator_secret()?, ecdh_responder_public()?)?.hex() == ecdh_shared()?.hex()
  assert crypto.p256_ecdh(ecdh_responder_secret()?, ecdh_initiator_public()?)?.hex() == ecdh_shared()?.hex()
}

test test_crypto_p256_ecdsa_signs_and_verifies {
  let public_key = p256_public_key()?
  assert crypto.p256_ecdsa_verify(public_key, b"sample", p256_rfc6979_signature()?)?
  assert !crypto.p256_ecdsa_verify(public_key, b"samplf", p256_rfc6979_signature()?)?
  let signature = crypto.p256_ecdsa_sign(p256_secret()?, b"gangnam style")?
  assert crypto.p256_ecdsa_verify(public_key, b"gangnam style", signature)?
  assert !crypto.p256_ecdsa_verify(public_key, b"gangnam style!", signature)?
  let flipped = if signature.byte_at(signature.len() - 1) == 0 { b"\x01" } else { b"\x00" }
  let changed = bytes.concat([signature[..signature.len() - 1], flipped])
  assert !crypto.p256_ecdsa_verify(public_key, b"gangnam style", changed)?
  assert !crypto.p256_ecdsa_verify(ecdh_initiator_public()?, b"gangnam style", signature)?
}

test test_crypto_p256_rejects_malformed_inputs {
  let secret = p256_secret()?
  let public_key = p256_public_key()?
  let signature = p256_rfc6979_signature()?
  test.error_kind(crypto.p256_public(secret[..31]), "crypto-p256-secret-length")
  test.error_kind(crypto.p256_public(b"\x00".repeat(32)?), "crypto-p256-secret")
  test.error_kind(crypto.p256_ecdsa_verify(public_key[..64], b"sample", signature), "crypto-p256-public-key")
  let off_curve = bytes.concat([b"\x04", b"\xff".repeat(64)?])
  test.error_kind(crypto.p256_ecdsa_verify(off_curve, b"sample", signature), "crypto-p256-public-key")
  test.error_kind(crypto.p256_ecdh(secret[..31], ecdh_responder_public()?), "crypto-p256-secret-length")
  test.error_kind(crypto.p256_ecdh(secret, off_curve), "crypto-p256-public-key")
}

test test_crypto_aes128_gcm_matches_nist_vectors {
  let zero_key = b"\x00".repeat(16)?
  let zero_nonce = b"\x00".repeat(12)?
  let empty_tag = from_b64("WOL8zvp+MGE2fx1XpOdFWg==")?
  assert crypto.aes128_gcm_seal(zero_key, zero_nonce, b"", b"")?.hex() == empty_tag.hex()
  let block = b"\x00".repeat(16)?
  let block_sealed = crypto.aes128_gcm_seal(zero_key, zero_nonce, b"", block)?
  assert block_sealed.hex() == "0388dace60b6a392f328c2b971b2fe78ab6e47d42cec13bdf53a67b21257bddf"
  assert (crypto.aes128_gcm_open(zero_key, zero_nonce, b"", block_sealed)? ?? b"") == block

  let key = b"\x10".repeat(16)?
  let nonce = b"\x20".repeat(12)?
  let aad = b"header"
  let plaintext = b"secret payload"
  let sealed = crypto.aes128_gcm_seal(key, nonce, aad, plaintext)?
  assert (crypto.aes128_gcm_open(key, nonce, aad, sealed)? ?? b"") == plaintext
  assert crypto.aes128_gcm_open(key, nonce, b"other", sealed)? == null
  assert crypto.aes128_gcm_open(key, nonce, b"", sealed)? == null
  let changed = bytes.concat([sealed[..sealed.len() - 1], b"\xff"])
  assert crypto.aes128_gcm_open(key, nonce, aad, changed)? == null
  test.error_kind(crypto.aes128_gcm_seal(key[..15], nonce, aad, plaintext), "crypto-aes-gcm-key-length")
  test.error_kind(crypto.aes128_gcm_seal(key, nonce[..11], aad, plaintext), "crypto-aes-gcm-nonce-length")
  test.error_kind(crypto.aes128_gcm_open(key, nonce, aad, sealed[..15]), "crypto-aes-gcm-length")
}

# RFC 7748 section 6.1 X25519 vectors.
pure x25519_alice_secret() -> Result[Bytes] { from_b64("dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo=") }
pure x25519_alice_public() -> Result[Bytes] { from_b64("hSDwCYkwp1R0i33ctD73Wg2/Og0mOBr066SpjqqbTmo=") }
pure x25519_bob_secret() -> Result[Bytes] { from_b64("XasIfmJKikt54X+Lg4AO5m87sSkmGLb9HC+LJ/+I4Os=") }
pure x25519_bob_public() -> Result[Bytes] { from_b64("3p7bfXt9wbTTW2HC7OQ1Nz+DQ8hbeGdNrfx+FG+IK08=") }
pure x25519_shared_secret() -> Result[Bytes] { from_b64("Sl2dW6TOLeFyjjv0gDUPJeB+IclH0Z4zdvCbPB4WF0I=") }
pure x25519_vec2_scalar() -> Result[Bytes] { from_b64("pUbja/BSfJ07FhVLgkZe3WIUTArB/FoYUGoiRLpEmsQ=") }
pure x25519_vec2_u() -> Result[Bytes] { from_b64("5ttoZ1gwMNs1lMGkJLFffHJmJOwmszU7EKkDptCrHEw=") }
pure x25519_vec2_out() -> Result[Bytes] { from_b64("w9pVN53pxpCOlOpN8o0ITzLszwNJHHH3VLQHVXeihVI=") }
pure x25519_vec3_scalar() -> Result[Bytes] { from_b64("S2bp1NG0Zzxa0iaRlX1q9cEbZCHg6gHULKQWnnkYug0=") }
pure x25519_vec3_u() -> Result[Bytes] { from_b64("5SEPEnhoEdP0t5WdBTiuLDHb5xBvwDw+/EzVSccVpJM=") }
pure x25519_vec3_out() -> Result[Bytes] { from_b64("lcvelHbokH16reRctLhz+ItZWmh5n6FS5vj3ZHqseVc=") }

# RFC 8439 section 2.8.2 ChaCha20-Poly1305 AEAD test vector.
pure chacha_key() -> Result[Bytes] { from_b64("gIGCg4SFhoeIiYqLjI2Oj5CRkpOUlZaXmJmam5ydnp8=") }
pure chacha_nonce() -> Result[Bytes] { from_b64("BwAAAEBBQkNERUZH") }
pure chacha_aad() -> Result[Bytes] { from_b64("UFFSU8DBwsPExcbH") }
pure chacha_sealed() -> Result[Bytes] { from_b64("0xqNNGSOYNt7hq+8U+9+wqSt7VEpbgj+qeK1pzbuYtY9vqRejKlnEoL6+2naknKLGnHeCp4GCykF1qW2fs07NpLdvX8td4uMmAOu4ygJG1j6syTk+tZ1lFWFgItIMde8P/Te8I5Lep3ldtJlhs7GS2EWGuELWU8J4mp+kC7L0GAGkQ==") }
pure rfc8439_plaintext() -> Bytes { bytes.from_text("Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.") }

test test_crypto_x25519_matches_rfc7748 {
  assert crypto.x25519_public(x25519_alice_secret()?)?.hex() == x25519_alice_public()?.hex()
  assert crypto.x25519_public(x25519_bob_secret()?)?.hex() == x25519_bob_public()?.hex()
  assert crypto.x25519_shared(x25519_alice_secret()?, x25519_bob_public()?)?.hex() == x25519_shared_secret()?.hex()
  assert crypto.x25519_shared(x25519_bob_secret()?, x25519_alice_public()?)?.hex() == x25519_shared_secret()?.hex()
  assert crypto.x25519_shared(x25519_vec2_scalar()?, x25519_vec2_u()?)?.hex() == x25519_vec2_out()?.hex()
  assert crypto.x25519_shared(x25519_vec3_scalar()?, x25519_vec3_u()?)?.hex() == x25519_vec3_out()?.hex()
  test.error_kind(crypto.x25519_public(x25519_alice_secret()?[..31]), "crypto-x25519-secret-length")
  test.error_kind(crypto.x25519_public(bytes.concat([x25519_alice_secret()?, b"\x00"])), "crypto-x25519-secret-length")
  test.error_kind(crypto.x25519_shared(x25519_alice_secret()?, x25519_bob_public()?[..31]), "crypto-x25519-public-key-length")
  test.error_kind(crypto.x25519_shared(x25519_alice_secret()?, b"\x00".repeat(32)?), "crypto-x25519-public-key")
}

test test_crypto_chacha20poly1305_matches_rfc8439 {
  let sealed = crypto.chacha20poly1305_seal(chacha_key()?, chacha_nonce()?, chacha_aad()?, rfc8439_plaintext())?
  assert sealed.hex() == chacha_sealed()?.hex()
  assert (crypto.chacha20poly1305_open(chacha_key()?, chacha_nonce()?, chacha_aad()?, sealed)? ?? b"") == rfc8439_plaintext()
  assert crypto.chacha20poly1305_open(chacha_key()?, chacha_nonce()?, b"other", sealed)? == null
  assert crypto.chacha20poly1305_open(chacha_key()?, chacha_nonce()?, b"", sealed)? == null
  let flipped = if sealed.byte_at(sealed.len() - 1) == 0 { b"\x01" } else { b"\x00" }
  let changed = bytes.concat([sealed[..sealed.len() - 1], flipped])
  assert crypto.chacha20poly1305_open(chacha_key()?, chacha_nonce()?, chacha_aad()?, changed)? == null
  test.error_kind(crypto.chacha20poly1305_seal(chacha_key()?[..31], chacha_nonce()?, chacha_aad()?, rfc8439_plaintext()), "crypto-chacha20poly1305-key-length")
  test.error_kind(crypto.chacha20poly1305_seal(chacha_key()?, chacha_nonce()?[..11], chacha_aad()?, rfc8439_plaintext()), "crypto-chacha20poly1305-nonce-length")
  test.error_kind(crypto.chacha20poly1305_open(chacha_key()?, chacha_nonce()?, chacha_aad()?, sealed[..15]), "crypto-chacha20poly1305-length")
}

test test_crypto_xchacha20poly1305_round_trips {
  let key = b"\x33".repeat(32)?
  let nonce = b"\x44".repeat(24)?
  let aad = b"header"
  let plaintext = b"xnet control message"
  let sealed = crypto.xchacha20poly1305_seal(key, nonce, aad, plaintext)?
  assert (crypto.xchacha20poly1305_open(key, nonce, aad, sealed)? ?? b"") == plaintext
  assert crypto.xchacha20poly1305_open(key, b"\x45".repeat(24)?, aad, sealed)? == null
  assert crypto.xchacha20poly1305_open(key, nonce, b"other", sealed)? == null
  let flipped = if sealed.byte_at(sealed.len() - 1) == 0 { b"\x01" } else { b"\x00" }
  let changed = bytes.concat([sealed[..sealed.len() - 1], flipped])
  assert crypto.xchacha20poly1305_open(key, nonce, aad, changed)? == null
  test.error_kind(crypto.xchacha20poly1305_seal(key, nonce[..23], aad, plaintext), "crypto-chacha20poly1305-nonce-length")
  test.error_kind(crypto.xchacha20poly1305_seal(key[..31], nonce, aad, plaintext), "crypto-chacha20poly1305-key-length")
  test.error_kind(crypto.xchacha20poly1305_open(key, nonce, aad, sealed[..15]), "crypto-chacha20poly1305-length")
}

test test_crypto_hkdf_sha256_matches_rfc5869 {
  let prk = crypto.hkdf_sha256_extract(hkdf_salt()?, hkdf_ikm()?)?
  assert prk.hex() == hkdf_prk()?.hex()
  assert crypto.hkdf_sha256_expand(prk, hkdf_info()?, length: 42)?.hex() == hkdf_okm()?.hex()
  test.error_kind(crypto.hkdf_sha256_expand(prk, hkdf_info()?, length: 0), "crypto-hkdf-length")
  test.error_kind(crypto.hkdf_sha256_expand(prk, hkdf_info()?, length: 8161), "crypto-hkdf-length")
  test.error_kind(crypto.hkdf_sha256_expand(b"", hkdf_info()?, length: 32), "crypto-hkdf-key-length")
}

test test_crypto_rsa_verify_pkcs1_sha256 {
  let public_key = rsa_public_key()?
  let signature = rsa_key_signature()?
  let message = b"xsh rsa pkcs1 test message"
  assert crypto.rsa_verify_pkcs1_sha256(public_key, message, signature)?
  assert !crypto.rsa_verify_pkcs1_sha256(public_key, b"xsh rsa pkcs1 test message!", signature)?
  let changed = bytes.concat([b"\x00", signature[1..]])
  assert !crypto.rsa_verify_pkcs1_sha256(public_key, message, changed)?
  test.error_kind(crypto.rsa_verify_pkcs1_sha256(b"\x30\x00", message, signature), "crypto-rsa-public-key")
}
