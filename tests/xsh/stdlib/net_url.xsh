type Param = {name: Str, value: Str}

test test_parse_url_splits_and_normalizes_an_address {
  let url = net.parse_url(" HTTPS://me:p%40ss@EXAMPLE.com:8443/a/./b/../c d?q=1#top\n")?
  assert url.href == "https://me:p%40ss@example.com:8443/a/c%20d?q=1#top"
  assert url.origin == "https://example.com:8443"
  assert url.scheme == "https"
  assert url.username == "me"
  assert url.password == "p%40ss"
  assert url.host == "example.com"
  assert url.port == 8443
  assert url.path == "/a/c%20d"
  assert url.query == "q=1"
  assert url.fragment == "top"
}

test test_parse_url_reports_absent_parts_as_null {
  let url = net.parse_url("https://example.com:443")?
  assert url.href == "https://example.com/"
  assert url.origin == "https://example.com"
  assert url.port == null
  assert url.query == null
  assert url.fragment == null
  assert url.params.is_empty()
  assert net.parse_url("https://example.com/?#")?.query == ""

  let data = net.parse_url("data:text/plain,hi")?
  assert data.origin == null
  assert data.host == null
  assert data.path == "text/plain,hi"
}

test test_parse_url_decodes_query_pairs_in_order {
  let expected: List[Param] = [
    {name: "b", value: "1 2"},
    {name: "a", value: "é&="},
    {name: "b", value: ""},
    {name: "", value: "x"},
  ]
  assert net.parse_url("https://example.com/?b=1+2&a=%C3%A9%26%3D&&b&=x")?.params == expected
}

test test_parse_url_resolves_a_reference {
  let base = "https://example.com/a/b?q=1#f"
  for {reference, href} in [
    {reference: "../c", href: "https://example.com/c"},
    {reference: "//cdn.example/x", href: "https://cdn.example/x"},
    {reference: "?p=2", href: "https://example.com/a/b?p=2"},
    {reference: "", href: "https://example.com/a/b?q=1"},
    {reference: "mailto:me@example.com", href: "mailto:me@example.com"},
  ] {
    assert net.parse_url(reference, base)?.href == href
  }
}

test test_parse_url_reads_hosts_as_browsers_do {
  assert net.parse_url("https://bücher.example/")?.host == "xn--bcher-kva.example"
  assert net.parse_url("https://ｅｘａｍｐｌｅ.com/")?.host == "example.com"
  assert net.parse_url("http://0x7f.1/")?.host == "127.0.0.1"
  assert net.parse_url("http://[::1]:80/")?.host == "[::1]"
}

test test_parse_url_refuses_malformed_addresses_without_repeating_them {
  for text in [
    "",
    "/hunter2",
    "https://",
    "https://me:hunter2@exa mple.com/",
    "https://me:hunter2@example.com:99999/",
    "https://[::1/hunter2",
    "https://xn--a/hunter2",
  ] {
    if let Err(.MalformedUrl {message}) = net.parse_url(text) {
      assert "hunter2" not in message
    } else {
      fail "expected a malformed URL error"
    }
  }
  assert net.parse_url("/a", "/b") is Err(.MalformedUrl {..})
}
