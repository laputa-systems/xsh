-- Generated from formal/tests/spec/*.xsh by
-- `cargo test -p xsh --lib syntax::spec_trees::write_spec_trees -- --ignored --exact`; do not edit.
import Xsh.Syntax.Core

namespace Xsh.Conformance.Spec.Trees

open Xsh.Syntax

/-- The spelling of name `i` is `names[i]!`. -/
def names : Array String := #["Broken", "Color", "Err", "Green", "Int", "Missing", "Ok", "Point", "Red", "SampleError", "Str", "a", "b", "byte_len", "case_block", "case_bytes", "case_color", "case_convert", "case_fallback", "case_if", "case_last", "case_list", "case_map", "case_match", "case_method", "case_named", "case_neg", "case_optional", "case_path", "case_pipe", "case_point", "case_rec", "case_regex", "case_shapes", "case_size", "case_slice", "case_stream", "case_sum", "case_tests", "case_text", "code", "double", "e", "first", "len", "matches", "maxsplit", "name", "r", "rest", "split", "total", "upper", "v", "value", "x", "xs", "y"]

def n (i : Nat) : RawName := ⟨⟨i % 4294967296, Nat.mod_lt _ (by decide)⟩⟩

/-- A top-level statement of a case file, with its exact source text. -/
structure Entry where
  text : String
  statement : Statement

set_option maxRecDepth 100000 in
/-- Each case file by its stem, with its top-level statements in order. -/
def files : List (String × List Entry) := [
  ("sample", [
    ⟨"var xs = [1, 2]", .binding .var (.name (n 56)) none (.list [.literal (.integer "1"), .literal (.integer "2")])⟩,
    ⟨"let case_sum = 1s + 2s", .binding .letBinding (.name (n 37)) none (.binary .add (.literal (.duration "1s")) (.literal (.duration "2s")))⟩,
    ⟨"let case_text = \"tab\\there \\u{e9}\".byte_len()", .binding .letBinding (.name (n 39)) none (.call (.field (.literal (.string "tab\there é")) (n 13)) [])⟩,
    ⟨"let case_bytes = b\"\\x00ab\".len()", .binding .letBinding (.name (n 15)) none (.call (.field (.literal (.bytes [0, 97, 98])) (n 44)) [])⟩,
    ⟨"let case_path = p\"/tmp/a\\\"b\".name()", .binding .letBinding (.name (n 28)) none (.call (.field (.literal (.path "/tmp/a\\\"b")) (n 47)) [])⟩,
    ⟨"let case_regex = rx\"a+\\d\".matches(\"aa1\")", .binding .letBinding (.name (n 32)) none (.call (.field (.literal (.regex "a+\\d")) (n 45)) [.positional (.literal (.string "aa1"))])⟩,
    ⟨"let case_size = 64MiB + xs[0]", .binding .letBinding (.name (n 34)) none (.binary .add (.literal (.integer "64MiB")) (.index (.ident (n 56)) (.literal (.integer "0")) false))⟩,
    ⟨"let case_rec = {...{b: 2}, a: 1}", .binding .letBinding (.name (n 31)) none (.record [.spread (.record [.named (n 12) (.literal (.integer "2"))]), .named (n 11) (.literal (.integer "1"))])⟩,
    ⟨"let case_match = match Ok(3) {\n    Ok(0) => \"zero\"\n    Ok(x) if x > 2 => \"big\"\n    Ok(_) => \"small\"\n    else => \"error\"\n}", .binding .letBinding (.name (n 23)) none (.matchExpr (.call (.ident (n 6)) [.positional (.literal (.integer "3"))]) [(.constructor (n 6) (some (.literal (.integer "0"))), none, .literal (.string "zero")), (.constructor (n 6) (some (.binding (n 55))), some (.binary .gt (.ident (n 55)) (.literal (.integer "2"))), .literal (.string "big")), (.constructor (n 6) (some .wildcard), none, .literal (.string "small")), (.wildcard, none, .literal (.string "error"))])⟩,
    ⟨"let case_shapes = match {a: [1, 2]} {\n    {a: [first, ..rest]} => first + rest.len()\n    {a: []} => 0\n    else => -1\n}", .binding .letBinding (.name (n 33)) none (.matchExpr (.record [.named (n 11) (.list [.literal (.integer "1"), .literal (.integer "2")])]) [(.record [(n 11, .list [.binding (n 43)] (some (.binding (n 49))))] false, none, .binary .add (.ident (n 43)) (.call (.field (.ident (n 49)) (n 44)) [])), (.record [(n 11, .list [] none)] false, none, .literal (.integer "0")), (.wildcard, none, .unary .neg (.literal (.integer "1")))])⟩,
    ⟨"let case_list = [x * 2 for x in xs if x > 1]", .binding .letBinding (.name (n 21)) none (.listComp (.binary .mul (.ident (n 55)) (.literal (.integer "2"))) [.each (.name (n 55)) (.ident (n 56)), .when (.binary .gt (.ident (n 55)) (.literal (.integer "1")))])⟩,
    ⟨"let case_map = {x: x * 2 for x in xs}", .binding .letBinding (.name (n 22)) none (.mapComp (.ident (n 55)) (.binary .mul (.ident (n 55)) (.literal (.integer "2"))) [.each (.name (n 55)) (.ident (n 56))])⟩,
    ⟨"let case_last = xs[-1]", .binding .letBinding (.name (n 20)) none (.index (.ident (n 56)) (.unary .neg (.literal (.integer "1"))) false)⟩,
    ⟨"let case_slice = xs[0..1]", .binding .letBinding (.name (n 35)) none (.slice (.ident (n 56)) (some (.literal (.integer "0"))) (some (.literal (.integer "1"))) false)⟩,
    ⟨"let r = Ok({a: 1})", .binding .letBinding (.name (n 48)) none (.call (.ident (n 6)) [.positional (.record [.named (n 11) (.literal (.integer "1"))])])⟩,
    ⟨"let case_optional = r?.a", .binding .letBinding (.name (n 27)) none (.nullSafeField (.ident (n 48)) (n 11))⟩,
    ⟨"let case_neg = -xs[0]", .binding .letBinding (.name (n 26)) none (.unary .neg (.index (.ident (n 56)) (.literal (.integer "0")) false))⟩,
    ⟨"let case_named = \"a,b\".split(\",\", maxsplit: 1)", .binding .letBinding (.name (n 25)) none (.call (.field (.literal (.string "a,b")) (n 50)) [.positional (.literal (.string ",")), .named (n 46) (.literal (.integer "1"))])⟩,
    ⟨"let case_convert = \"7\" as Int", .binding .letBinding (.name (n 17)) none (.convert (.literal (.string "7")) (.named (n 4)))⟩,
    ⟨"let case_if = if xs.len() > 1 { \"many\" } else { \"few\" }", .binding .letBinding (.name (n 19)) none (.ifExpr [(.binary .gt (.call (.field (.ident (n 56)) (n 44)) []) (.literal (.integer "1")), .valueBlock [.expression (.literal (.string "many"))])] (.valueBlock [.expression (.literal (.string "few"))]))⟩,
    ⟨"let case_block = {\n    let y = 2\n    y * 3\n}", .binding .letBinding (.name (n 14)) none (.valueBlock [.binding .letBinding (.name (n 57)) none (.literal (.integer "2")), .expression (.binary .mul (.ident (n 57)) (.literal (.integer "3")))])⟩,
    ⟨"let case_tests = Ok(3) is Ok(_) and 4 != 5 and 1 not in xs", .binding .letBinding (.name (n 38)) none (.binary .and (.binary .and (.matchExpr (.call (.ident (n 6)) [.positional (.literal (.integer "3"))]) [(.constructor (n 6) (some .wildcard), none, .literal (.bool true)), (.wildcard, none, .literal (.bool false))]) (.binary .ne (.literal (.integer "4")) (.literal (.integer "5")))) (.binary .notMember (.literal (.integer "1")) (.ident (n 56))))⟩,
    ⟨"pure double(value: Int) -> Int {\n    value * 2\n}", .functionDef .pure (n 41) [.mk (n 54) (some (.named (n 4))) none false] none (some (.named (n 4))) [.expression (.binary .mul (.ident (n 54)) (.literal (.integer "2")))] none false⟩,
    ⟨"type Point = {x: Int, y: Int}", .typeDef (n 7) [] (.recordSchema [.mk (n 55) (.named (n 4)) none, .mk (n 57) (.named (n 4)) none]) false none⟩,
    ⟨"enum Color {\n    Red,\n    Green,\n}", .typeDef (n 1) [] (.tagUnion [.mk (n 8) [] none, .mk (n 3) [] none]) false none⟩,
    ⟨"error SampleError = Missing(name: Str) | Broken(code: Int)", .errorDef (n 9) [.mk (n 5) [(n 47, .named (n 10))] [], .mk (n 0) [(n 40, .named (n 4))] []]⟩,
    ⟨"let case_point = Point(x: 1, y: xs[0])", .binding .letBinding (.name (n 30)) none (.call (.ident (n 7)) [.named (n 55) (.literal (.integer "1")), .named (n 57) (.index (.ident (n 56)) (.literal (.integer "0")) false)])⟩,
    ⟨"let case_color: Color = .Red", .binding .letBinding (.name (n 16)) (some (.named (n 1))) (.field .item (n 8))⟩,
    ⟨"var total = 0", .binding .var (.name (n 51)) none (.literal (.integer "0"))⟩,
    ⟨"for x in xs {\n    total += x\n}", .forStmt (.name (n 55)) (.ident (n 56)) [.assign (.name (n 51)) .add (.ident (n 55))]⟩,
    ⟨"if let Ok(v) = Ok(1) {\n    total = v\n}", .ifStmt [(.patternCondition (.call (.ident (n 6)) [.positional (.literal (.integer "1"))]) (.constructor (n 6) (some (.binding (n 53)))), [.assign (.name (n 51)) .set (.ident (n 53))])] none⟩,
    ⟨"print \"done\" when total > 0", .sugar .whenForm (.ifStmt [(.binary .gt (.ident (n 51)) (.literal (.integer "0")), [.command (.core .print [.word [.quoted "done"]]) false])] none)⟩,
    ⟨"let case_fallback = Err(\"e\") ?? { |e| e.byte_len() }", .binding .letBinding (.name (n 18)) none (.binary .resultFallback (.call (.ident (n 2)) [.positional (.literal (.string "e"))]) (.handlerBlock (some (n 42)) [.expression (.call (.field (.ident (n 42)) (n 13)) [])]))⟩,
    ⟨"let case_stream = xs |> map { |x| x + 1 } |> collect()", .binding .letBinding (.name (n 36)) none (.structuredPipeline (.ident (n 56)) [.stream .map [] (some ([n 55], [.expression (.binary .add (.ident (n 55)) (.literal (.integer "1")))])), .stream .collect [] none])⟩,
    ⟨"let case_pipe = 3 |> double(_)", .binding .letBinding (.name (n 29)) none (.valuePipelineCall (.literal (.integer "3")) (.call (.ident (n 41)) [.positional .valuePipelineHole]))⟩,
    ⟨"let case_method = \"a\" |> upper()", .binding .letBinding (.name (n 24)) none (.call (.field (.literal (.string "a")) (n 52)) [])⟩])]

end Xsh.Conformance.Spec.Trees
