##! Unicode normalization on `Str`. Expected values are what CPython
##! `unicodedata` returns for the same text.

test test_str_normalization_forms_compose_and_decompose {
  let text = "\u{e9} \u{c5} \u{fb01} \u{bd} \u{2460} \u{216b}"
  assert text.nfc() == text
  assert text.nfd() == "e\u{301} A\u{30a} \u{fb01} \u{bd} \u{2460} \u{216b}"
  assert text.nfkc() == "\u{e9} \u{c5} fi 1\u{2044}2 1 XII"
  assert text.nfkd() == "e\u{301} A\u{30a} fi 1\u{2044}2 1 XII"
  assert text.nfd().nfc() == text
  assert "\u{ac00}".nfd() == "\u{1100}\u{1161}"
  assert "\u{ac00}".nfkd() == "\u{1100}\u{1161}"
  assert "\u{1100}\u{1161}".nfc() == "\u{ac00}"
  assert "\u{1c5}".nfkc() == "D\u{17e}"
  assert "\u{1c5}".nfkd() == "Dz\u{30c}"
}

test test_str_normalization_keeps_exclusions_and_orders_marks {
  # U+0915 U+093C is a composition exclusion.
  for text in ["\u{915}\u{93c}", "q\u{323}\u{307}"] {
    assert [text.nfc(), text.nfd(), text.nfkc(), text.nfkd()] == [text, text, text, text]
  }
  assert "q\u{307}\u{323}".nfd() == "q\u{323}\u{307}"
  assert "plain ASCII #1".nfkd() == "plain ASCII #1"
  assert "".nfc() == ""
}

test test_str_remove_combining_strips_accents_after_decomposition {
  let text = "Cr\u{e8}me Br\u{fb}l\u{e9}e \u{2014} \u{1c4} \u{939}\u{93f}\u{928}\u{94d}\u{926}\u{940}"
  # The virama has a combining class; the vowel signs do not.
  assert text.nfkd().remove_combining() == "Creme Brulee \u{2014} DZ \u{939}\u{93f}\u{928}\u{926}\u{940}"
  assert "\u{e9}".remove_combining() == "\u{e9}"
  assert "e\u{301}".remove_combining() == "e"
  assert "\u{dc}ber Stra\u{df}e".nfkd().remove_combining().lower() == "uber stra\u{df}e"
}

test test_str_normalization_applies_to_a_slice_of_a_string {
  let text = "a\u{e9}b"
  assert text.byte_slice(1, length: 2).nfd() == "e\u{301}"
}
