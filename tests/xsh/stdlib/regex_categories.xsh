##! Unicode general category classes. Expected values are what V8 returns for
##! the same pattern and text under its `u` flag.

test test_regex_category_classes_select_and_split_unicode_text {
  let text = "Ĳssel—東京 ½ cafe\u{301} ٣ⅷ!"
  assert rx"[^\p{L}\p{N}]+".replace(text, with: "-") == "Ĳssel-東京-½-cafe-٣ⅷ-"
  assert rx"\p{M}".replace(text, with: "") == "Ĳssel—東京 ½ cafe ٣ⅷ!"
  assert [found.text for found in rx"[\p{L}\p{N}][\p{L}\p{N}\p{M}]*".find(text)] == ["Ĳssel", "東京", "½", "cafe\u{301}", "٣ⅷ"]
  assert rx"[\p{P}\p{S}\s]+".replace("a—b + c€", with: " ") == "a b c "
  assert rx"\P{L}+".replace("é1 ß", with: "") == "éß"
  assert rx"[\P{L}x]+".replace("ax1é", with: "") == "aé"
  assert rx"\pL+".find("1éa")[0].text == "éa"
}

test test_regex_category_classes_work_beside_ascii_classes_and_assertions {
  assert rx"^\w+$".matches("é") == false
  assert rx"^[\w\p{L}]+$".matches("é_1")
  assert rx"(?<!\p{L})art".replace("éart art", with: "x") == "éart x"
  assert rx"(?i)^\p{Lu}+$".matches("aB")
  assert rx"(?i)^[\p{Lu}]+$".matches("aB")
  assert rx"(?i)^\P{Lu}+$".matches("aB")
  assert rx"(?i)^[^\p{Lu}]+$".matches("a") == false
  assert rx"^\p{Lu}+$".matches("aB") == false
}

test test_regex_rejects_unknown_category_names {
  for pattern in [r"\p{Script=Latin}", r"\p{White_Space}", r"\p{l}", r"\p{L", r"\p"] {
    test.error_kind(regex.compile(pattern), "regex-compile")
  }
}
