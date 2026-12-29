const rfc8032_vector_one_public_key = b"\xd7\x5a\x98\x01\x82\xb1\x0a\xb7\xd5\x4b\xfe\xd3\xc9\x64\x07\x3a\x0e\xe1\x72\xf3\xda\xa6\x23\x25\xaf\x02\x1a\x68\xf7\x07\x51\x1a"
const rfc8032_vector_one_signature = b"\xe5\x56\x43\x00\xc3\x60\xac\x72\x90\x86\xe2\xcc\x80\x6e\x82\x8a\x84\x87\x7f\x1e\xb8\xe5\xd9\x74\xd8\x73\xe0\x65\x22\x49\x01\x55\x5f\xb8\x82\x15\x90\xa3\x3b\xac\xc6\x1e\x39\x70\x1c\xf9\xb4\x6b\xd2\x5b\xf5\xf0\x59\x5b\xbe\x24\x65\x51\x41\x43\x8e\x7a\x10\x0b"
const rfc8032_vector_two_public_key = b"\x3d\x40\x17\xc3\xe8\x43\x89\x5a\x92\xb7\x0a\xa7\x4d\x1b\x7e\xbc\x9c\x98\x2c\xcf\x2e\xc4\x96\x8c\xc0\xcd\x55\xf1\x2a\xf4\x66\x0c"
const rfc8032_vector_two_signature = b"\x92\xa0\x09\xa9\xf0\xd4\xca\xb8\x72\x0e\x82\x0b\x5f\x64\x25\x40\xa2\xb2\x7b\x54\x16\x50\x3f\x8f\xb3\x76\x22\x23\xeb\xdb\x69\xda\x08\x5a\xc1\xe4\x3e\x15\x99\x6e\x45\x8f\x36\x13\xd0\xf1\x1d\x8c\x38\x7b\x2e\xae\xb4\x30\x2a\xee\xb0\x0d\x29\x16\x12\xbb\x0c\x00"
const rfc8032_vector_one_seed = b"\x9d\x61\xb1\x9d\xef\xfd\x5a\x60\xba\x84\x4a\xf4\x92\xec\x2c\xc4\x44\x49\xc5\x69\x7b\x32\x69\x19\x70\x3b\xac\x03\x1c\xae\x7f\x60"
const rfc8032_vector_two_seed = b"\x4c\xcd\x08\x9b\x28\xff\x96\xda\x9d\xb6\xc3\x46\xec\x11\x4e\x0f\x5b\x8a\x31\x9f\x35\xab\xa6\x24\xda\x8c\xf6\xed\x4f\xb8\xa6\xfb"
const rfc8032_vector_three_seed = b"\xc5\xaa\x8d\xf4\x3f\x9f\x83\x7b\xed\xb7\x44\x2f\x31\xdc\xb7\xb1\x66\xd3\x85\x35\x07\x6f\x09\x4b\x85\xce\x3a\x2e\x0b\x44\x58\xf7"
const rfc8032_vector_three_public_key = b"\xfc\x51\xcd\x8e\x62\x18\xa1\xa3\x8d\xa4\x7e\xd0\x02\x30\xf0\x58\x08\x16\xed\x13\xba\x33\x03\xac\x5d\xeb\x91\x15\x48\x90\x80\x25"
const rfc8032_vector_three_signature = b"\x62\x91\xd6\x57\xde\xec\x24\x02\x48\x27\xe6\x9c\x3a\xbe\x01\xa3\x0c\xe5\x48\xa2\x84\x74\x3a\x44\x5e\x36\x80\xd7\xdb\x5a\xc3\xac\x18\xff\x9b\x53\x8d\x16\xf2\x90\xae\x67\xf7\x60\x98\x4d\xc6\x59\x4a\x7c\x15\xe9\x71\x6e\xd2\x8d\xc0\x27\xbe\xce\xea\x1e\xc4\x0a"

test test_crypto_ed25519_verifies_rfc8032_and_rejects_tampering {
  assert crypto.ed25519_verify(
    message: b"",
    public_key: rfc8032_vector_one_public_key,
    signature: rfc8032_vector_one_signature,
  )?
  assert crypto.ed25519_verify(
    message: b"\x72",
    public_key: rfc8032_vector_two_public_key,
    signature: rfc8032_vector_two_signature,
  )?
  assert !crypto.ed25519_verify(
    b"\x00",
    rfc8032_vector_one_public_key,
    rfc8032_vector_one_signature,
  )?
  assert !crypto.ed25519_verify(
    b"",
    rfc8032_vector_two_public_key,
    rfc8032_vector_one_signature,
  )?

  let changed_signature = bytes.concat([
    b"\x00",
    rfc8032_vector_one_signature[1..64],
  ])
  assert !crypto.ed25519_verify(
    b"",
    rfc8032_vector_one_public_key,
    changed_signature,
  )?
}

test test_crypto_ed25519_rejects_malformed_keys_and_lengths {
  let invalid_public_key = bytes.concat([
    b"\xff\xff\xff\xff",
    b"\xff\xff\xff\xff",
    b"\xff\xff\xff\xff",
    b"\xff\xff\xff\xff",
    b"\xff\xff\xff\xff",
    b"\xff\xff\xff\xff",
    b"\xff\xff\xff\xff",
    b"\xff\xff\xff\xff",
  ])
  test.error_kind(
    crypto.ed25519_verify(
      b"",
      rfc8032_vector_one_public_key[0..31],
      rfc8032_vector_one_signature,
    ),
    "crypto-ed25519-public-key-length",
  )
  test.error_kind(
    crypto.ed25519_verify(
      b"",
      bytes.concat([rfc8032_vector_one_public_key, b"\x00"]),
      rfc8032_vector_one_signature,
    ),
    "crypto-ed25519-public-key-length",
  )
  test.error_kind(
    crypto.ed25519_verify(
      b"",
      rfc8032_vector_one_public_key,
      rfc8032_vector_one_signature[0..63],
    ),
    "crypto-ed25519-signature-length",
  )
  test.error_kind(
    crypto.ed25519_verify(
      b"",
      rfc8032_vector_one_public_key,
      bytes.concat([rfc8032_vector_one_signature, b"\x00"]),
    ),
    "crypto-ed25519-signature-length",
  )
  test.error_kind(
    crypto.ed25519_verify(
      b"",
      invalid_public_key,
      rfc8032_vector_one_signature,
    ),
    "crypto-ed25519-public-key",
  )
}


test test_crypto_ed25519_signs_rfc8032_vectors {
  assert crypto.ed25519_public(rfc8032_vector_one_seed)?.hex() == rfc8032_vector_one_public_key.hex()
  assert crypto.ed25519_public(rfc8032_vector_two_seed)?.hex() == rfc8032_vector_two_public_key.hex()
  assert crypto.ed25519_public(rfc8032_vector_three_seed)?.hex() == rfc8032_vector_three_public_key.hex()
  assert crypto.ed25519_sign(rfc8032_vector_one_seed, b"")?.hex() == rfc8032_vector_one_signature.hex()
  assert crypto.ed25519_sign(rfc8032_vector_two_seed, b"\x72")?.hex() == rfc8032_vector_two_signature.hex()
  assert crypto.ed25519_sign(rfc8032_vector_three_seed, b"\xaf\x82")?.hex() == rfc8032_vector_three_signature.hex()
  let public_key = crypto.ed25519_public(rfc8032_vector_one_seed)?
  let signature = crypto.ed25519_sign(rfc8032_vector_one_seed, b"challenge")?
  assert crypto.ed25519_verify(b"challenge", public_key, signature)?
  assert !crypto.ed25519_verify(b"challengf", public_key, signature)?
  assert !crypto.ed25519_verify(b"challenge", rfc8032_vector_two_public_key, signature)?
  let flipped = if signature.byte_at(signature.len() - 1) == 0 { b"\x01" } else { b"\x00" }
  let changed = bytes.concat([signature[..signature.len() - 1], flipped])
  assert !crypto.ed25519_verify(b"challenge", public_key, changed)?
}

test test_crypto_ed25519_sign_rejects_malformed_seeds {
  test.error_kind(crypto.ed25519_public(rfc8032_vector_one_seed[..31]), "crypto-ed25519-secret-length")
  test.error_kind(crypto.ed25519_public(bytes.concat([rfc8032_vector_one_seed, b"\x00"])), "crypto-ed25519-secret-length")
  test.error_kind(crypto.ed25519_sign(rfc8032_vector_one_seed[..31], b"message"), "crypto-ed25519-secret-length")
  test.error_kind(crypto.ed25519_sign(bytes.concat([rfc8032_vector_one_seed, b"\x00"]), b"message"), "crypto-ed25519-secret-length")
}

type HmacVector = {key: Bytes, message: Bytes, tag: Str}

pure rfc4231_vectors() -> Result[List[HmacVector]] {
  let long_key = b"\xaa".repeat(131)?
  Ok([
    {key: b"\x0b".repeat(20)?, message: b"Hi There", tag: "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"},
    {key: b"Jefe", message: b"what do ya want for nothing?", tag: "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"},
    {key: b"\xaa".repeat(20)?, message: b"\xdd".repeat(50)?, tag: "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe"},
    {
      key: b"\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\x0f\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19",
      message: b"\xcd".repeat(50)?,
      tag: "82558a389a443c0ea4cc819899f2083a85f0faa3e578f8077a2e3ff46729665b",
    },
    {
      key: long_key,
      message: b"Test Using Larger Than Block-Size Key - Hash Key First",
      tag: "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
    },
    {
      key: long_key,
      message: b"This is a test using a larger than block-size key and a larger than block-size data. The key needs to be hashed before being used by the HMAC algorithm.",
      tag: "9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2",
    },
  ])
}

test test_crypto_hmac_sha256_matches_rfc4231 {
  for vector in rfc4231_vectors()? {
    let tag = crypto.hmac_sha256(vector.key, vector.message)?
    assert tag.hex() == vector.tag
    assert crypto.hmac_sha256_verify(key: vector.key, message: vector.message, tag: tag.base64().base64_decode()?)?
  }
  assert crypto.hmac_sha256(b"", b"")? != hash.sha256(b"")
}

test test_crypto_hmac_sha256_verify_refuses_any_other_tag {
  let key = b"\x0c".repeat(20)?
  let message = b"Test With Truncation"
  let tag = crypto.hmac_sha256(key, message)?.base64().base64_decode()?
  # RFC 4231 case 5 publishes only the first 16 bytes of this tag.
  assert tag[..16].hex() == "a3b6167473100ee06e0c796c2955552b"
  assert crypto.hmac_sha256_verify(key, message, tag)?
  assert !crypto.hmac_sha256_verify(key, message, tag[..16])?
  assert !crypto.hmac_sha256_verify(key, message, b"")?
  assert !crypto.hmac_sha256_verify(key, message, bytes.concat([tag, b"\x00"]))?
  assert !crypto.hmac_sha256_verify(key, message, bytes.concat([b"\x00", tag[1..]]))?
  assert !crypto.hmac_sha256_verify(key, message, bytes.concat([tag[..31], b"\x00"]))?
  assert !crypto.hmac_sha256_verify(b"other", message, tag)?
  assert !crypto.hmac_sha256_verify(key, b"other", tag)?
}

test test_aes128_cmac_rfc4493 {
  let key = b"\x2b\x7e\x15\x16\x28\xae\xd2\xa6\xab\xf7\x15\x88\x09\xcf\x4f\x3c"
  let block = b"\x6b\xc1\xbe\xe2\x2e\x40\x9f\x96\xe9\x3d\x7e\x11\x73\x93\x17\x2a"
  assert crypto.aes128_cmac(key, b"")?.hex() == "bb1d6929e95937287fa37d129b756746"
  assert crypto.aes128_cmac(key, block)?.hex() == "070a16b46b4d4144f79bdd9dd04a287c"
  let rest = b"\xae\x2d\x8a\x57\x1e\x03\xac\x9c\x9e\xb7\x6f\xac\x45\xaf\x8e\x51\x30\xc8\x1c\x46\xa3\x5c\xe4\x11\xe5\xfb\xc1\x19\x1a\x0a\x52\xef\xf6\x9f\x24\x45\xdf\x4f\x9b\x17\xad\x2b\x41\x7b\xe6\x6c\x37\x10"
  let message = bytes.concat([block, rest])
  assert crypto.aes128_cmac(key, message[..40])?.hex() == "dfa66747de9ae63030ca32611497c827"
  assert crypto.aes128_cmac(key, message)?.hex() == "51f0bebf7e3b9d92fc49741779363cfe"
  test.error_kind(crypto.aes128_cmac(key[..15], block), "crypto-aes128-key-length")
}

test test_sae_group_19_mutual_confirmation {
  let local = b"\x02\x00\x00\x00\x00\x01"
  let peer = b"\x02\x00\x00\x00\x00\x02"
  let order = b"\xff\xff\xff\xff\x00\x00\x00\x00\xff\xff\xff\xff\xff\xff\xff\xff\xbc\xe6\xfa\xad\xa7\x17\x9e\x84\xf3\xb9\xca\xc2\xfc\x63\x25\x51"
  for h2e in [true, false] {
    let a = crypto.sae_p256_start(b"fixture", b"lab", local, peer, h2e)?
    let b = crypto.sae_p256_start(b"fixture", b"lab", peer, local, h2e)?
    assert a.commit.len() == 96
    assert a.commit != b.commit
    let sender = crypto.sae_p256_confirm(a.state, b.commit, 1)?
    let receiver = crypto.sae_p256_confirm(b.state, a.commit, 2)?
    assert sender.len() == 32
    let x = crypto.sae_p256_finish(a.state, b.commit, 2, receiver)?
    let y = crypto.sae_p256_finish(b.state, a.commit, 1, sender)?
    assert x.pmk.len() == 32 and x.pmkid.len() == 16
    assert crypto.constant_time_equal(x.pmk, y.pmk) and x.pmkid == y.pmkid
    test.error_kind(crypto.sae_p256_finish(a.state, b.commit, 1, receiver), "crypto-sae-confirm")
    test.error_kind(crypto.sae_p256_finish(a.state, b.commit, 2, receiver[..31]), "crypto-sae-confirm")
    test.error_kind(crypto.sae_p256_confirm(a.state, a.commit, 1), "crypto-sae-invalid")
    test.error_kind(crypto.sae_p256_confirm(a.state, b.commit[..95], 1), "crypto-sae-invalid")
    test.error_kind(crypto.sae_p256_confirm(a.state, bytes.zero(96)?, 1), "crypto-sae-invalid")
    let swapped = bytes.concat([b.commit[..32], b.commit[64..], b.commit[32..64]])
    test.error_kind(crypto.sae_p256_confirm(a.state, swapped, 1), "crypto-sae-invalid")
    for scalar in [bytes.concat([bytes.zero(31)?, b"\x01"]), order, b"\xff".repeat(32)?] {
      test.error_kind(crypto.sae_p256_confirm(a.state, bytes.concat([scalar, b.commit[32..]]), 1), "crypto-sae-invalid")
    }
    test.error_kind(crypto.sae_p256_confirm(a.state, b.commit, 65536), "crypto-sae-invalid")
    test.error_kind(crypto.sae_p256_confirm(b"", b.commit, 1), "crypto-sae-invalid")
  }
  test.error_kind(crypto.sae_p256_start(b"", b"lab", local, peer, true), "crypto-sae-invalid")
  test.error_kind(crypto.sae_p256_start(b"fixture", b"lab", local, local, true), "crypto-sae-invalid")
}

test test_crypto_constant_time_equal {
  assert crypto.constant_time_equal(b"", b"")
  assert crypto.constant_time_equal(b"\x00abc", b"\x00abc")
  assert !crypto.constant_time_equal(b"xabc", b"\x00abc")
  assert !crypto.constant_time_equal(b"\x00abc", b"\x00abd")
  assert !crypto.constant_time_equal(b"abc", b"abcd")
  assert !crypto.constant_time_equal(b"abcd", b"abc")
}

test test_crypto_hmac_sha1_rfc2202_and_fixed_128_bit_tag {
  let key = b"Jefe"
  let message = b"what do ya want for nothing?"
  let tag = b"\xef\xfc\xdf\x6a\xe5\xeb\x2f\xa2\xd2\x74\x16\xd5\xf1\x84\xdf\x9c\x25\x9a\x7c\x79"
  assert crypto.hmac_sha1(key, message)? == tag
  assert crypto.hmac_sha1_128_verify(key, message, tag[0..16])?
  assert !crypto.hmac_sha1_128_verify(key, b"changed", tag[0..16])?
  assert !crypto.hmac_sha1_128_verify(key, message, tag[0..15])?
  assert !crypto.hmac_sha1_128_verify(key, message, tag)?
  assert !crypto.hmac_sha1_128_verify(key, message, tag[4..20])?
  assert !crypto.hmac_sha1_128_verify(key, message, b"")?
}

test test_crypto_pbkdf2_hmac_sha1_rfc6070 {
  let derived = crypto.pbkdf2_hmac_sha1(
    password: b"passwordPASSWORDpassword",
    salt: b"saltSALTsaltSALTsaltSALTsaltSALTsalt",
    iterations: 4096,
    length: 25,
  )?
  assert derived.hex() == "3d2eec4fe41c849b80c8d83662c0e44a8b291a964cf2f07038"
  assert crypto.pbkdf2_hmac_sha1(b"pass\x00word", b"sa\x00lt", 4096, 16)?.hex() == "56fa6aa75548099dcc37d7f03425e0c3"
  test.error_kind(crypto.pbkdf2_hmac_sha1(b"p", b"s", 5000001, 21), "crypto-pbkdf2-range")
}

test test_crypto_aes128_key_unwrap_rfc3394 {
  let key = b"\x00\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\x0f"
  let wrapped = b"\x1f\xa6\x8b\x0a\x81\x12\xb4\x47\xae\xf3\x4b\xd8\xfb\x5a\x7b\x82\x9d\x3e\x86\x23\x71\xd2\xcf\xe5"
  assert crypto.aes128_key_unwrap(key, wrapped)?.hex() == "00112233445566778899aabbccddeeff"
  let changed = bytes.concat([wrapped[0..23], b"\xe4"])
  test.error_kind(crypto.aes128_key_unwrap(key, changed), "crypto-aes128-integrity")
  test.error_kind(crypto.aes128_key_unwrap(bytes.zero(16)?, wrapped), "crypto-aes128-integrity")
  test.error_kind(crypto.aes128_key_unwrap(key[0..15], wrapped), "crypto-aes128-key-length")
  test.error_kind(crypto.aes128_key_unwrap(key, wrapped[0..16]), "crypto-aes128-wrapped-length")
  test.error_kind(crypto.aes128_key_unwrap(key, bytes.concat([wrapped, b"x"])), "crypto-aes128-wrapped-length")
}

test test_crypto_pbkdf2_hmac_sha256_matches_published_keys {
  # The first three are RFC 6070's inputs with SHA-256, the fourth is the salted
  # password of RFC 7677's login, and the last has a key longer than a block.
  let vectors = [
    {
      password: b"password",
      salt: b"salt",
      iterations: 1,
      key: "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b",
    },
    {
      password: b"password",
      salt: b"salt",
      iterations: 4096,
      key: "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a",
    },
    {
      password: b"passwordPASSWORDpassword",
      salt: b"saltSALTsaltSALTsaltSALTsaltSALTsalt",
      iterations: 4096,
      key: "348c89dbcbd32b2f32d814b8116e84cf2b17347ebc1800181c4e2a1fb8dd53e1c635518c7dac47e9",
    },
    {
      password: b"pencil",
      salt: "W22ZaJ0SNY7soEsUEjb6gQ==".base64_decode()?,
      iterations: 4096,
      key: "c4a49510323ab4f952cac1fa99441939e78ea74d6be81ddf7096e87513dc615d",
    },
    {
      password: b"k".repeat(70)?,
      salt: b"",
      iterations: 2,
      key: "bed0926f5c648dbc182940dd3d8e7c91ca78bff2c829d3fc7147b333bd9f2fce10",
    },
  ]
  for vector in vectors {
    let key = crypto.pbkdf2_hmac_sha256(
      vector.password,
      vector.salt,
      iterations: vector.iterations,
      length: vector.key.byte_len() / 2,
    )?
    assert key.hex() == vector.key
  }
}

test test_crypto_pbkdf2_hmac_sha256_bounds_its_work {
  let refused = [
    {iterations: 0, length: 32},
    {iterations: -1, length: 32},
    {iterations: 1, length: 0},
    {iterations: 1, length: -1},
    {iterations: 10000001, length: 32},
    {iterations: 5000001, length: 33},
    {iterations: 1, length: 320000001},
    {iterations: 4294967296, length: 1},
    {iterations: 1, length: 9223372036854775807},
  ]
  for limits in refused {
    test.error_kind(crypto.pbkdf2_hmac_sha256(b"p", b"s", ...limits), "crypto-pbkdf2-range")
    test.error_kind(crypto.pbkdf2_hmac_sha1(b"p", b"s", ...limits), "crypto-pbkdf2-range")
  }
}
