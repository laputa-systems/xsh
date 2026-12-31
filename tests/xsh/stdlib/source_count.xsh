use stdlib.source_count as counts

test test_plain_counts_lines_without_a_phantom_final_record {
  assert counts.plain(b"") == counts.Lines(total: 0, code: 0, comment: 0, blank: 0, shebang: 0)
  assert counts.plain(b"\n") == counts.Lines(total: 1, code: 0, comment: 0, blank: 1, shebang: 0)
  assert counts.plain(b"\xef\xbb\xbf") == counts.Lines(total: 0, code: 0, comment: 0, blank: 0, shebang: 0)
  assert counts.plain(b"\xef\xbb\xbf\r\n{}\n \t\x0b\x0c\r\n[]") == counts.Lines(total: 4, code: 2, comment: 0, blank: 2, shebang: 0)
}

test test_plain_counts_markers_as_data {
  let text = b"#!tool\n// text\n/* text */\n\xff\n\xc2\xa0\n\r"
  assert counts.plain(text) == counts.Lines(total: 6, code: 5, comment: 0, blank: 1, shebang: 0)
}
