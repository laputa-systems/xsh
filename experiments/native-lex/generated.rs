use xsh::native_lex::{
    At, Case, Exit, R, Requirement, Runtime, Shape, V, failure, find, present, raise, settle, text_in, unwrap,
};

pub struct Image {
    shape0: Shape<6>,
    shape1: Shape<4>,
    constant0: V,
    constant1: V,
    constant2: V,
    constant3: V,
}

impl Image {
    pub fn new(rt: &Runtime<'_>) -> Result<Self, String> {
        Ok(Self {
            shape0: rt.shape(["end", "last_line", "line", "literal", "start", "text"]),
            shape1: rt.shape(["lines", "mates", "size", "tokens"]),
            constant0: V::str(""),
            constant1: V::str("("),
            constant2: V::str("["),
            constant3: V::str("{"),
        })
    }
}

pub fn xsh_lex(rt: &mut Runtime<'_>, image: &Image, s0: &str, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, "");
let mut s4 = (0_i64);
let mut s7 = { let mut s5 = V::empty_list();
{ { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(4810, 4885))?; position += 1; let mut s6 = value; { let item = V::int(s4); rt.list_push(&mut s5, item); }
s4 = { let value = (s6.text().len() as i64); rt.add(s4, value, At(4851, 4883))? };
 } }
{ let item = V::int(s4); rt.list_push(&mut s5, item); }
 }
s5 };
let mut s8 = (0_i64);
let mut s9 = (1_i64);
let mut s44 = { let mut s10 = V::empty_list();
{ while (s8 < s3.borrow().count()) { rt.poll(At(4986, 11505))?; let mut s11 = match s3.borrow().get(s8) { Some(value) => value.to_owned(), None => image.constant0.clone() };
let mut s12 = match s3.borrow().get(rt.add(s8, (1_i64), At(5086, 5096))?) { Some(value) => value.to_owned(), None => image.constant0.clone() };
if matches!(s11.text(), " " | "\t" | "\r" | "\n") { if (s11.text() == "\n") { s9 = { let value = (1_i64); rt.add(s9, value, At(5179, 5188))? };
 }
s8 = { let value = (1_i64); rt.add(s8, value, At(5199, 5211))? };
continue;
 }
if ((s11.text() == "/") && (s12.text() == "/")) { while ((s8 < s3.borrow().count()) && (match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } != "\n")) { rt.poll(At(5286, 5366))?; s8 = { let value = (1_i64); rt.add(s8, value, At(5353, 5364))? };
 }
continue;
 }
if ((s11.text() == "/") && (s12.text() == "*")) { let mut s13 = s9;
s8 = { let value = (2_i64); rt.add(s8, value, At(5472, 5484))? };
let mut s14 = (1_i64);
while ((s8 < s3.borrow().count()) && (s14 > (0_i64))) { rt.poll(At(5514, 5864))?; if ((match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } == "/") && (match s3.borrow().get(rt.add(s8, (1_i64), At(5618, 5628))?) { Some(value) => value.text(), None => "" } == "*")) { s14 = { let value = (1_i64); rt.add(s14, value, At(5646, 5657))? };
s8 = { let value = (2_i64); rt.add(s8, value, At(5658, 5669))? };
 } else if ((match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } == "*") && (match s3.borrow().get(rt.add(s8, (1_i64), At(5728, 5738))?) { Some(value) => value.text(), None => "" } == "/")) { s14 = { let value = (1_i64); rt.sub(s14, value, At(5756, 5767))? };
s8 = { let value = (2_i64); rt.add(s8, value, At(5768, 5779))? };
 } else { if (match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } == "\n") { s9 = { let value = (1_i64); rt.add(s9, value, At(5828, 5837))? };
 }
s8 = { let value = (1_i64); rt.add(s8, value, At(5841, 5852))? };
 }
 }
if (s14 != (0_i64)) { match { let a0 = s0; let a1 = s13; let a2 = "unterminated block comment"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(5889, 5951))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(5889, 5951))) };
 }
continue;
 }
let mut s15 = s8;
let mut s16 = s9;
if (((s11.text() == "r") && (s12.text() == "#")) && { let a0 = match s3.borrow().get(rt.add(s8, (2_i64), At(6098, 6108))?) { Some(value) => value.text(), None => "" }; xsh_ident_start(rt, image, a0) }?) { s8 = { let value = (3_i64); rt.add(s8, value, At(6127, 6139))? };
while { let a0 = match s3.borrow().get(s8) { Some(value) => value.text(), None => "" }; xsh_ident_part(rt, image, a0) }? { rt.poll(At(6147, 6204))?; s8 = { let value = (1_i64); rt.add(s8, value, At(6191, 6202))? };
 }
{ let item = { let f0 = rt.byte_slice(s1, rt.list_at(s7.borrow(), s15, At(6244, 6258))?.int(), rt.sub(rt.list_at(s7.borrow(), s8, At(6268, 6283))?.int(), rt.list_at(s7.borrow(), s15, At(6286, 6300))?.int(), At(6268, 6300))?, At(6226, 6301))?; let f1 = V::int(s15); let f2 = V::int(s8); let f3 = V::int(s16); let f4 = V::int(s9); let f5 = V::bool(false); image.shape0.record([f2, f4, f3, f5, f1, f0]) }; rt.list_push(&mut s10, item); }
continue;
 }
let mut s20 = s8;
let mut s21 = false;
if (matches!(s11.text(), "b" | "c") && matches!(s12.text(), "\"" | "'")) { s20 = { let value = (1_i64); rt.add(s20, value, At(6510, 6520))? };
 }
if ((s11.text() == "r") || (matches!(s11.text(), "b" | "c") && (s12.text() == "r"))) { s20 = rt.add(s8, (if (s11.text() == "r") { { (1_i64) } } else { { (2_i64) } }), At(6608, 6653))?;
while (match s3.borrow().get(s20) { Some(value) => value.text(), None => "" } == "#") { rt.poll(At(6662, 6714))?; s20 = { let value = (1_i64); rt.add(s20, value, At(6702, 6712))? };
 }
if (match s3.borrow().get(s20) { Some(value) => value.text(), None => "" } == "\"") { s21 = true;
 } else { s20 = s8;
 }
 }
let mut s22 = match s3.borrow().get(s20) { Some(value) => value.to_owned(), None => image.constant0.clone() };
if (((s11.text() == "c") && (s20 > s8)) && (s22.text() == "'")) { match { let a0 = s0; let a1 = s9; let a2 = "C character literal is unsupported"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(6917, 6981))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(6917, 6981))) };
 }
if (s21 && (rt.sub(rt.sub(s20, s15, At(7001, 7014))?, (if (s11.text() == "r") { { (1_i64) } } else { { (2_i64) } }), At(7001, 7053))? > (255_i64))) { match { let a0 = s0; let a1 = s9; let a2 = "too many raw literal delimiters"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(7062, 7123))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(7062, 7123))) };
 }
let mut s23 = ((s22.text() == "\"") || ((s20 > s8) && (s22.text() == "'")));
if ((s22.text() == "'") && (s20 == s8)) { if { let a0 = s12.text(); xsh_ident_start(rt, image, a0) }? { let mut s24 = rt.add(s8, (2_i64), At(7393, 7403))?;
while { let a0 = match s3.borrow().get(s24) { Some(value) => value.text(), None => "" }; xsh_ident_part(rt, image, a0) }? { rt.poll(At(7414, 7465))?; s24 = { let value = (1_i64); rt.add(s24, value, At(7455, 7463))? };
 }
if (match s3.borrow().get(s24) { Some(value) => value.text(), None => "" } != "'") { s8 = s24;
{ let item = { let f0 = rt.byte_slice(s1, rt.list_at(s7.borrow(), s15, At(7579, 7593))?.int(), rt.sub(rt.list_at(s7.borrow(), s8, At(7603, 7618))?.int(), rt.list_at(s7.borrow(), s15, At(7621, 7635))?.int(), At(7603, 7635))?, At(7561, 7636))?; let f1 = V::int(s15); let f2 = V::int(s8); let f3 = V::int(s16); let f4 = V::int(s9); let f5 = V::bool(false); image.shape0.record([f2, f4, f3, f5, f1, f0]) }; rt.list_push(&mut s10, item); }
continue;
 }
if (s24 != rt.add(s8, (2_i64), At(7769, 7779))?) { match { let a0 = s0; let a1 = s9; let a2 = "multi-character Rust character literal"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(7782, 7850))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(7782, 7850))) };
 }
 }
s23 = true;
 }
if s23 { s8 = rt.add(s20, (1_i64), At(7930, 7939))?;
let mut s28 = false;
let mut s29 = (0_i64);
while (s8 < s3.borrow().count()) { rt.poll(At(7999, 10971))?; let mut s30 = match s3.borrow().get(s8) { Some(value) => value.to_owned(), None => image.constant0.clone() };
if (s30.text() == s22.text()) { let mut s31 = rt.add(s8, (1_i64), At(8130, 8140))?;
if s21 { let mut s32 = rt.sub(rt.sub(s20, s15, At(8189, 8202))?, (if (s11.text() == "r") { { (1_i64) } } else { { (2_i64) } }), At(8189, 8241))?;
let mut s33 = (0_i64);
while ((s33 < s32) && (match s3.borrow().get(s31) { Some(value) => value.text(), None => "" } == "#")) { rt.poll(At(8284, 8363))?; s33 = { let value = (1_i64); rt.add(s33, value, At(8341, 8352))? };
s31 = { let value = (1_i64); rt.add(s31, value, At(8353, 8361))? };
 }
if (s33 != s32) { s8 = { let value = (1_i64); rt.add(s8, value, At(8399, 8411))? };
continue;
 }
 }
s8 = s31;
s28 = true;
break;
 }
if ((s30.text() == "\\") && !(s21)) { s8 = { let value = (1_i64); rt.add(s8, value, At(8569, 8581))? };
if (s8 >= s3.borrow().count()) { break;
 }
let mut s34 = match s3.borrow().get(s8) { Some(value) => value.to_owned(), None => image.constant0.clone() };
if !(matches!(s34.text(), "\\" | "\"" | "'" | "n" | "r" | "t" | "0" | "x" | "u" | "\n" | "\r")) { match { let a0 = s0; let a1 = s9; let a2 = "unsupported Rust escape"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(8766, 8819))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(8766, 8819))) };
 }
if (s34.text() == "\n") { s9 = { let value = (1_i64); rt.add(s9, value, At(8854, 8863))? };
 }
if ((s22.text() == "'") && matches!(s34.text(), "\n" | "\r")) { match { let a0 = s0; let a1 = s16; let a2 = "newline in character escape"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(8927, 8990))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(8927, 8990))) };
 }
if (s34.text() == "u") { if (s11.text() == "b") { match { let a0 = s0; let a1 = s9; let a2 = "Unicode escape in byte literal"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(9058, 9118))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(9058, 9118))) };
 }
if (match s3.borrow().get(rt.add(s8, (1_i64), At(9149, 9159))?) { Some(value) => value.text(), None => "" } != "{") { match { let a0 = s0; let a1 = s9; let a2 = "malformed Unicode escape"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(9177, 9231))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(9177, 9231))) };
 }
s8 = { let value = (2_i64); rt.add(s8, value, At(9248, 9260))? };
let mut s35 = (0_i64);
let mut s36 = (0_i64);
while ((s8 < s3.borrow().count()) && (match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } != "}")) { rt.poll(At(9332, 9780))?; let mut s37 = match s3.borrow().get(s8) { Some(value) => value.to_owned(), None => image.constant0.clone() };
if (s37.text() != "_") { if !(text_in(s37.text(), "0123456789abcdefABCDEF")) { match { let a0 = s0; let a1 = s9; let a2 = "malformed Unicode escape"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(9545, 9599))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(9545, 9599))) };
 }
s35 = { let value = (1_i64); rt.add(s35, value, At(9620, 9632))? };
s36 = rt.add(rt.mul(s36, (16_i64), At(9659, 9670))?, match find("0123456789abcdef", (rt.lower(s37.text(), At(9698, 9711))?).borrow().text()) { None => (0_i64), Some(value) => { let s38 = value; s38 } }, At(9659, 9718))?;
 }
s8 = { let value = (1_i64); rt.add(s8, value, At(9753, 9765))? };
 }
if (((match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } != "}") || (s35 == (0_i64))) || (s35 > (6_i64))) { match { let a0 = s0; let a1 = s16; let a2 = "malformed Unicode escape"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(9862, 9922))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(9862, 9922))) };
 }
if ((s36 > (1114111_i64)) || ((s36 >= (55296_i64)) && (s36 <= (57343_i64)))) { match { let a0 = s0; let a1 = s9; let a2 = "invalid Unicode scalar escape"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(10002, 10061))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(10002, 10061))) };
 }
 } else if (s34.text() == "x") { for mut s39 in [(1_i64), (2_i64)] { rt.poll(At(10116, 10350))?; let mut s40 = match s3.borrow().get(rt.add(s8, s39, At(10177, 10192))?) { Some(value) => value.to_owned(), None => image.constant0.clone() };
if ((s40.text() == "") || !(text_in(s40.text(), "0123456789abcdefABCDEF"))) { match { let a0 = s0; let a1 = s9; let a2 = "malformed hexadecimal escape"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(10274, 10332))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(10274, 10332))) };
 }
 }
if (((s11.text() != "b") && (s11.text() != "c")) && text_in((rt.lower(match s3.borrow().get(rt.add(s8, (1_i64), At(10417, 10427))?) { Some(value) => value.text(), None => "" }, At(10406, 10443))?).borrow().text(), "89abcdef")) { match { let a0 = s0; let a1 = s9; let a2 = "non-ASCII hexadecimal escape"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(10460, 10518))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(10460, 10518))) };
 }
s8 = { let value = (2_i64); rt.add(s8, value, At(10535, 10547))? };
 }
s8 = { let value = (1_i64); rt.add(s8, value, At(10573, 10585))? };
s29 = { let value = (1_i64); rt.add(s29, value, At(10597, 10610))? };
continue;
 }
if ((s11.text() == "b") && ((s30.text().len() as i64) > (1_i64))) { match { let a0 = s0; let a1 = s9; let a2 = "non-ASCII byte literal"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(10698, 10750))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(10698, 10750))) };
 }
if (s30.text() == "\n") { if (s22.text() == "'") { match { let a0 = s0; let a1 = s16; let a2 = "newline in character literal"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(10816, 10880))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(10816, 10880))) };
 }
s9 = { let value = (1_i64); rt.add(s9, value, At(10895, 10905))? };
 }
s29 = { let value = (1_i64); rt.add(s29, value, At(10927, 10940))? };
s8 = { let value = (1_i64); rt.add(s8, value, At(10950, 10962))? };
 }
if !(s28) { match { let a0 = s0; let a1 = s16; let a2 = "unterminated Rust literal"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(10994, 11055))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(10994, 11055))) };
 }
if ((s22.text() == "'") && (s29 != (1_i64))) { match { let a0 = s0; let a1 = s16; let a2 = "invalid character literal"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(11105, 11166))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(11105, 11166))) };
 }
 } else { s8 = { let value = (1_i64); rt.add(s8, value, At(11192, 11204))? };
if { let a0 = s11.text(); xsh_ident_start(rt, image, a0) }? { while { let a0 = match s3.borrow().get(s8) { Some(value) => value.text(), None => "" }; xsh_ident_part(rt, image, a0) }? { rt.poll(At(11248, 11305))?; s8 = { let value = (1_i64); rt.add(s8, value, At(11292, 11303))? };
 }
 }
 }
{ let item = { let f0 = rt.byte_slice(s1, rt.list_at(s7.borrow(), s15, At(11361, 11375))?.int(), rt.sub(rt.list_at(s7.borrow(), s8, At(11385, 11400))?.int(), rt.list_at(s7.borrow(), s15, At(11403, 11417))?.int(), At(11385, 11417))?, At(11343, 11418))?; let f1 = V::int(s15); let f2 = V::int(s8); let f3 = V::int(s16); let f4 = V::int(s9); let f5 = V::bool(s23); image.shape0.record([f2, f4, f3, f5, f1, f0]) }; rt.list_push(&mut s10, item); }
 }
 }
s10 };
let mut s45 = V::empty_list();
let mut s46 = (0_i64);
let mut s47 = V::empty_map();
let mut s48 = (0_i64);
{ let list = s44.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(11593, 12257))?; position += 1; let mut s49 = value; if (!(image.shape0.field(s49, 3, At(11623, 11635), rt)?.bool()) && matches!(image.shape0.field(s49, 5, At(11640, 11649), rt)?.text(), "(" | "[" | "{")) { if (s46 < s45.borrow().count()) { { let key = s46; let value = V::int(s48); rt.list_store(&mut s45, key, value, At(11702, 11722))?; }
 } else { { let item = V::int(s48); rt.list_push(&mut s45, item); }
 }
s46 = { let value = (1_i64); rt.add(s46, value, At(11757, 11768))? };
 }
if (!(image.shape0.field(s49, 3, At(11783, 11795), rt)?.bool()) && matches!(image.shape0.field(s49, 5, At(11800, 11809), rt)?.text(), ")" | "]" | "}")) { if (s46 == (0_i64)) { match { let a0 = s0; let a1 = image.shape0.field(s49, 2, At(11874, 11883), rt)?.int(); let a2 = "unmatched closing delimiter"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(11853, 11915))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(11853, 11915))) };
 }
let mut s50 = rt.list_at(s45.borrow(), rt.sub(s46, (1_i64), At(11944, 11953))?, At(11938, 11954))?.int();
let mut s51 = (if (image.shape0.field(s49, 5, At(11979, 11988), rt)?.text() == ")") { { image.constant1.clone() } } else if (image.shape0.field(s49, 5, At(12012, 12021), rt)?.text() == "]") { { image.constant2.clone() } } else { { image.constant3.clone() } });
if (image.shape0.field(rt.list_at(s44.borrow(), s50, At(12059, 12074))?, 5, At(12059, 12079), rt)?.text() != s51.text()) { match { let a0 = s0; let a1 = image.shape0.field(s49, 2, At(12115, 12124), rt)?.int(); let a2 = "mismatched Rust delimiters"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(12094, 12155))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(12094, 12155))) };
 }
{ let key = s50; let value = V::int(s48); rt.int_map_store(&mut s47, key, value); }
{ let key = s48; let value = V::int(s50); rt.int_map_store(&mut s47, key, value); }
s46 = { let value = (1_i64); rt.sub(s46, value, At(12222, 12233))? };
 }
s48 = { let value = (1_i64); rt.add(s48, value, At(12243, 12254))? };
 } }
if (s46 > (0_i64)) { match { let a0 = s0; let a1 = image.shape0.field(rt.list_at(s44.borrow(), rt.list_at(s45.borrow(), (0_i64), At(12303, 12311))?.int(), At(12296, 12312))?, 2, At(12296, 12317), rt)?.int(); let a2 = "unclosed Rust delimiter"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(12275, 12345))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(12275, 12345))) };
 }
let mut s52 = (if (s1 == "") { { (0_i64) } } else { { rt.sub(s9, (if s1.ends_with("\n") { { (1_i64) } } else { { (0_i64) } }), At(12394, 12445))? } });
return Ok({ let f0 = s44; let f1 = s47; let f2 = V::int(s3.borrow().count()); let f3 = V::int(s52); image.shape1.record([f3, f1, f2, f0]) });
}

pub fn xsh_invalid(rt: &mut Runtime<'_>, image: &Image, s0: &str, s1: i64, s2: &str) -> Result<(), Exit> {
return Err::<(), Exit>({ let s4 = V::str(s0); { let s5 = s1; { let s6 = V::str(s2); raise("MetricError", "MetricError", "Invalid", vec![("path", s4), ("line", V::int(s5)), ("detail", s6)]) } } });
}

pub fn xsh_ident_part(rt: &mut Runtime<'_>, image: &Image, s0: &str) -> Result<bool, Exit> {
return Ok(({ let a0 = s0; xsh_ident_start(rt, image, a0) }? || ((s0 != "") && text_in(s0, "0123456789"))));
}

pub fn xsh_ident_start(rt: &mut Runtime<'_>, image: &Image, s0: &str) -> Result<bool, Exit> {
return Ok(((s0 != "") && (text_in(s0, "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_") || ((s0.len() as i64) > (1_i64)))));
}
