use stdlib.redact

test redact_hides_known_secrets_longest_first {
  assert redact.text("token=hunter22 and hunter22 again; other=safe", secrets: ["hunter22", ""]) == "token=[redacted] and [redacted] again; other=safe"
  assert redact.text("abc abcdef $1", secrets: ["abc", "abcdef", "$1"]) == "[redacted] [redacted] [redacted]"
  assert redact.text("https://u:t0ken@example.invalid/ t0ken", secrets: ["t0ken"]) == "https://[redacted]@example.invalid/ [redacted]"
}

test redact_hides_each_shape_and_keeps_its_context {
  let cases = [
    ["https://user:pa@ss@example.com/a and git+ssh://git@host/b", "https://[redacted]@example.com/a and git+ssh://[redacted]@host/b"],
    ["https://u:p?x@example.com/", "https://[redacted]@example.com/"],
    ["event=boot token=sentinel-9f4c password: hunter2 end", "event=boot token=[redacted] password: [redacted] end"],
    ["Authorization: Bearer abc123 ssh-ed25519 AAAAC3NzaC1lZDI1NTE5 host", "Authorization: Bearer [redacted] ssh-ed25519 [redacted] host"],
    ["bearer a.b~c+/=- x", "bearer [redacted] x"],
    ["authorization: Basic dXNlcjpw x", "authorization: Basic [redacted] x"],
    ["Authorization: opaque x", "Authorization: [redacted] x"],
    ["Fix it. token=ghp_abcdefghijklmnop", "Fix it. token=[redacted]"],
    ["saw ghp_abcdefghijklmnop, sk-abcdefghijkl and xoxb-123456789012", "saw [redacted], [redacted] and [redacted]"],
    ["ghp_abcdefghijkltoken=hidden x", "[redacted]=[redacted] x"],
    ["password: Bearer abc123 x", "password: [redacted] [redacted] x"],
    ["key AKIAABCDEFGHIJKLMNOP.", "key [redacted]."],
    ["AWS_SECRET_ACCESS_KEY=a/b x", "AWS_SECRET_ACCESS_KEY=[redacted] x"],
    ["authorized_keys: ssh-rsa AAAA= x", "authorized_keys: [redacted] [redacted] x"],
    ["password='two words' x", "password=[redacted] x"],
    ["password:\n  hunter2\nuser: x", "password:\n  [redacted]\nuser: x"],
    [r"""{"password": "a \" b", "name": "c"}""", r"""{"password": [redacted] "name": "c"}"""],
    ["k=-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n-----END OPENSSH PRIVATE KEY-----\nend", "k=[redacted]\nend"],
    ["-----BEGIN PGP PRIVATE KEY BLOCK-----\ncut off", "[redacted]"],
  ]
  for case in cases {
    let shown = redact.text(case[0])
    assert shown == case[1], shown
    assert redact.text(shown) == shown, shown
  }
}

# Made-up tokens, in pieces so that no scanner takes them for real ones.
test redact_hides_bare_tokens_of_known_services {
  let letters = "Ab3dEf6hIj9kLm2nOp5qRs8tUv1wXy4zAb7c"
  let tokens = [
    f"npm_{letters}",
    f"glpat-{letters.byte_slice(0, 20)}",
    f"glpat-{letters}.01.0w1abcdef",
    f"gldt-{letters.byte_slice(0, 20)}",
    f"tskey-auth-kAb3dEf6CNTRL-{letters}",
    f"tskey-client-kAb3dEf6CNTRL-{letters}",
    f"AIza{letters.byte_slice(0, 32)}-_x",
    f"cfut_{letters}Ab3d1f",
    f"cfat_{letters}Ab3d1f",
    f"eyJ{letters}.eyJ{letters}.{letters}-_x",
    f"eyJ{letters}.eyJ{letters}",
    f"eyJ{letters}..{letters}.{letters}.{letters}",
  ]
  for token in tokens {
    assert redact.text(token) == "[redacted]", token
    assert redact.text(f"saw {token}, twice: '{token}'.") == "saw [redacted], twice: '[redacted]'.", token
    assert redact.text(f"https://host/a?k={token}&b=1") == "https://host/a?k=[redacted]&b=1", token
  }
}

test redact_keeps_words_hashes_and_long_names {
  let hash = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
  let ordinary = [
    "npm_config_registry npm_lifecycle_event npm_package_dependencies_typescript",
    "npm-shrinkwrap.json glpat gl-paragraph-with-a-long-name glpat-doc",
    "tskey-auth tskey-auth-example-docs AIzawa eyJ eyJson.parse cfut_token",
    f"{hash} sha256:{hash} sha256-n4bQgYhMfWWaL+qgxVrQFaO/TxsrC4Is0V1sFbDwCgg= {hash.byte_slice(0, 40)}",
    "123e4567-e89b-12d3-a456-426614174000 AVeryLongTypeNameThatGoesOnForManyLetters",
    "global-settings-of-the-whole-workspace glass-door-with-a-very-long-name",
    "a_very_long_function_name_that_goes_on_for_many_words_1234567890",
    "crates/xsh-registry/src/signature/modules.rs 1.2.3-beta.4+build.5678901234567890",
  ]
  for text in ordinary { assert redact.text(text) == text, redact.text(text) }
}

test redact_covers_every_secret_name {
  for name in ["password", "passwd", "passphrase", "secret", "token", "api_key", "api-key", "APIKEY", "private_key", "private-key", "authorized_key", "authorized-keys", "tskey", "credential", "credentials", "masterkey"] {
    for separator in ["=", ": ", " = ", ":\t"] {
      let shown = redact.text(f"a my_{name}{separator}hunter2 b")
      assert shown == f"a my_{name}{separator}[redacted] b", shown
    }
  }
}

test redact_keeps_ordinary_text {
  let ordinary = "task-management-system: 3 files, monkey: 4, git@github.com:acme/tool.git, https://example.com/a?b=c#d, ssh-ed25519"
  assert redact.text(ordinary) == ordinary
  assert redact.text("") == ""
}

test redact_urls_keeps_only_where_a_url_points {
  let cases = [
    ["é https://u:p@example.com/path?token=secret#x and https://a:b@host/x#s", "é https://example.com/path and https://host/x"],
    ["https://u:p@host/path?secret=x\u{a0}trailer", "https://host/path\u{a0}trailer"],
    ["x https://u:p@host/a\" tail", "x https://host/a\" tail"],
    ["https://u:p@[::1]:443/p?q", "https://[::1]:443/p"],
    ["git+https://u:password@host/path?token=secret#frag", "git+https://host/path"],
    ["https://host?q@r <http://h/p>", "https://host <http://h/p>"],
    ["git@github.com:acme/tool.git", "git@github.com:acme/tool.git"],
  ]
  for case in cases {
    let shown = redact.urls(case[0])
    assert shown == case[1], shown
  }
}
