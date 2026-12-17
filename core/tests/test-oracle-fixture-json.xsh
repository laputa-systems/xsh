use data.awk.fixture_json as awk_fixture
use data.sed.cases as sed_cases
use data.sed.fixture_json as sed_fixture

test awk_generator_json_matches_committed_fixture_bytes { |ctx|
  let file = fp"{ctx.core_dir}/tests/data/awk/cases.json"
  let rows: List[awk_fixture.Stored] = json.decode(file.read_text()?)?.require()?
  let generated = bytes.from_text(awk_fixture.encode_rows(rows)?)
  assert generated == file.read_bytes()?, "awk cases.json bytes differ from the generator"
}

test sed_generator_json_matches_committed_fixture_bytes { |ctx|
  let root = fp"{ctx.core_dir}/tests/data/sed"
  let file = fp"{root}/cases.jsonl"
  let generated = bytes.from_text(sed_fixture.encode_rows(sed_cases.all())?)
  assert generated == file.read_bytes()?, "sed cases.jsonl bytes differ from the generator"

  for fixture in sed_cases.fixtures() {
    let input = fp"{root}/fixtures/{fixture.name}"
    assert input.read_bytes()? == fixture.data, f"sed fixture {fixture.name} bytes differ from the generator"
  }
}
