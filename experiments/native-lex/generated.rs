use xsh::native_lex::{
    At, Case, Exit, R, Requirement, Runtime, Shape, V, failure, find, present, raise, settle, text_in, unwrap,
};

pub struct Image {
    shape0: Shape<6>,
    shape1: Shape<5>,
    constant0: V,
    constant1: V,
    constant2: V,
    constant3: V,
}

impl Image {
    pub fn new(rt: &Runtime<'_>) -> Result<Self, String> {
        Ok(Self {
            shape0: rt.shape(["end", "last_line", "line", "literal", "start", "text"]),
            shape1: rt.shape(["lines", "marks", "mates", "size", "tokens"]),
            constant0: V::str(""),
            constant1: V::str("("),
            constant2: V::str("["),
            constant3: V::str("{"),
        })
    }
}

pub fn xsh_lex_scalars(rt: &mut Runtime<'_>, image: &Image, s0: &str, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, "");
let mut s4 = (0_i64);
let mut s7 = { let mut s5 = V::empty_list();
{ { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(9121, 9196))?; position += 1; let mut s6 = value; { let item = V::int(s4); rt.list_push(&mut s5, item); }
s4 = { let value = (s6.text().len() as i64); rt.add(s4, value, At(9162, 9194))? };
 } }
{ let item = V::int(s4); rt.list_push(&mut s5, item); }
 }
s5 };
let mut s8 = (0_i64);
let mut s9 = (1_i64);
let mut s44 = { let mut s10 = V::empty_list();
{ while (s8 < s3.borrow().count()) { rt.poll(At(9297, 15816))?; let mut s11 = match s3.borrow().get(s8) { Some(value) => value.to_owned(), None => image.constant0.clone() };
let mut s12 = match s3.borrow().get(rt.add(s8, (1_i64), At(9397, 9407))?) { Some(value) => value.to_owned(), None => image.constant0.clone() };
if matches!(s11.text(), " " | "\t" | "\r" | "\n") { if (s11.text() == "\n") { s9 = { let value = (1_i64); rt.add(s9, value, At(9490, 9499))? };
 }
s8 = { let value = (1_i64); rt.add(s8, value, At(9510, 9522))? };
continue;
 }
if ((s11.text() == "/") && (s12.text() == "/")) { while ((s8 < s3.borrow().count()) && (match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } != "\n")) { rt.poll(At(9597, 9677))?; s8 = { let value = (1_i64); rt.add(s8, value, At(9664, 9675))? };
 }
continue;
 }
if ((s11.text() == "/") && (s12.text() == "*")) { let mut s13 = s9;
s8 = { let value = (2_i64); rt.add(s8, value, At(9783, 9795))? };
let mut s14 = (1_i64);
while ((s8 < s3.borrow().count()) && (s14 > (0_i64))) { rt.poll(At(9825, 10175))?; if ((match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } == "/") && (match s3.borrow().get(rt.add(s8, (1_i64), At(9929, 9939))?) { Some(value) => value.text(), None => "" } == "*")) { s14 = { let value = (1_i64); rt.add(s14, value, At(9957, 9968))? };
s8 = { let value = (2_i64); rt.add(s8, value, At(9969, 9980))? };
 } else if ((match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } == "*") && (match s3.borrow().get(rt.add(s8, (1_i64), At(10039, 10049))?) { Some(value) => value.text(), None => "" } == "/")) { s14 = { let value = (1_i64); rt.sub(s14, value, At(10067, 10078))? };
s8 = { let value = (2_i64); rt.add(s8, value, At(10079, 10090))? };
 } else { if (match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } == "\n") { s9 = { let value = (1_i64); rt.add(s9, value, At(10139, 10148))? };
 }
s8 = { let value = (1_i64); rt.add(s8, value, At(10152, 10163))? };
 }
 }
if (s14 != (0_i64)) { match { let a0 = s0; let a1 = s13; let a2 = "unterminated block comment"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(10200, 10262))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(10200, 10262))) };
 }
continue;
 }
let mut s15 = s8;
let mut s16 = s9;
if (((s11.text() == "r") && (s12.text() == "#")) && { let a0 = match s3.borrow().get(rt.add(s8, (2_i64), At(10409, 10419))?) { Some(value) => value.text(), None => "" }; xsh_ident_start(rt, image, a0) }?) { s8 = { let value = (3_i64); rt.add(s8, value, At(10438, 10450))? };
while { let a0 = match s3.borrow().get(s8) { Some(value) => value.text(), None => "" }; xsh_ident_part(rt, image, a0) }? { rt.poll(At(10458, 10515))?; s8 = { let value = (1_i64); rt.add(s8, value, At(10502, 10513))? };
 }
{ let item = { let f0 = rt.byte_slice(s1, rt.list_at(s7.borrow(), s15, At(10555, 10569))?.int(), rt.sub(rt.list_at(s7.borrow(), s8, At(10579, 10594))?.int(), rt.list_at(s7.borrow(), s15, At(10597, 10611))?.int(), At(10579, 10611))?, At(10537, 10612))?; let f1 = V::int(s15); let f2 = V::int(s8); let f3 = V::int(s16); let f4 = V::int(s9); let f5 = V::bool(false); image.shape0.record([f2, f4, f3, f5, f1, f0]) }; rt.list_push(&mut s10, item); }
continue;
 }
let mut s20 = s8;
let mut s21 = false;
if (matches!(s11.text(), "b" | "c") && matches!(s12.text(), "\"" | "'")) { s20 = { let value = (1_i64); rt.add(s20, value, At(10821, 10831))? };
 }
if ((s11.text() == "r") || (matches!(s11.text(), "b" | "c") && (s12.text() == "r"))) { s20 = rt.add(s8, (if (s11.text() == "r") { { (1_i64) } } else { { (2_i64) } }), At(10919, 10964))?;
while (match s3.borrow().get(s20) { Some(value) => value.text(), None => "" } == "#") { rt.poll(At(10973, 11025))?; s20 = { let value = (1_i64); rt.add(s20, value, At(11013, 11023))? };
 }
if (match s3.borrow().get(s20) { Some(value) => value.text(), None => "" } == "\"") { s21 = true;
 } else { s20 = s8;
 }
 }
let mut s22 = match s3.borrow().get(s20) { Some(value) => value.to_owned(), None => image.constant0.clone() };
if (((s11.text() == "c") && (s20 > s8)) && (s22.text() == "'")) { match { let a0 = s0; let a1 = s9; let a2 = "C character literal is unsupported"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(11228, 11292))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(11228, 11292))) };
 }
if (s21 && (rt.sub(rt.sub(s20, s15, At(11312, 11325))?, (if (s11.text() == "r") { { (1_i64) } } else { { (2_i64) } }), At(11312, 11364))? > (255_i64))) { match { let a0 = s0; let a1 = s9; let a2 = "too many raw literal delimiters"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(11373, 11434))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(11373, 11434))) };
 }
let mut s23 = ((s22.text() == "\"") || ((s20 > s8) && (s22.text() == "'")));
if ((s22.text() == "'") && (s20 == s8)) { if { let a0 = s12.text(); xsh_ident_start(rt, image, a0) }? { let mut s24 = rt.add(s8, (2_i64), At(11704, 11714))?;
while { let a0 = match s3.borrow().get(s24) { Some(value) => value.text(), None => "" }; xsh_ident_part(rt, image, a0) }? { rt.poll(At(11725, 11776))?; s24 = { let value = (1_i64); rt.add(s24, value, At(11766, 11774))? };
 }
if (match s3.borrow().get(s24) { Some(value) => value.text(), None => "" } != "'") { s8 = s24;
{ let item = { let f0 = rt.byte_slice(s1, rt.list_at(s7.borrow(), s15, At(11890, 11904))?.int(), rt.sub(rt.list_at(s7.borrow(), s8, At(11914, 11929))?.int(), rt.list_at(s7.borrow(), s15, At(11932, 11946))?.int(), At(11914, 11946))?, At(11872, 11947))?; let f1 = V::int(s15); let f2 = V::int(s8); let f3 = V::int(s16); let f4 = V::int(s9); let f5 = V::bool(false); image.shape0.record([f2, f4, f3, f5, f1, f0]) }; rt.list_push(&mut s10, item); }
continue;
 }
if (s24 != rt.add(s8, (2_i64), At(12080, 12090))?) { match { let a0 = s0; let a1 = s9; let a2 = "multi-character Rust character literal"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(12093, 12161))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(12093, 12161))) };
 }
 }
s23 = true;
 }
if s23 { s8 = rt.add(s20, (1_i64), At(12241, 12250))?;
let mut s28 = false;
let mut s29 = (0_i64);
while (s8 < s3.borrow().count()) { rt.poll(At(12310, 15282))?; let mut s30 = match s3.borrow().get(s8) { Some(value) => value.to_owned(), None => image.constant0.clone() };
if (s30.text() == s22.text()) { let mut s31 = rt.add(s8, (1_i64), At(12441, 12451))?;
if s21 { let mut s32 = rt.sub(rt.sub(s20, s15, At(12500, 12513))?, (if (s11.text() == "r") { { (1_i64) } } else { { (2_i64) } }), At(12500, 12552))?;
let mut s33 = (0_i64);
while ((s33 < s32) && (match s3.borrow().get(s31) { Some(value) => value.text(), None => "" } == "#")) { rt.poll(At(12595, 12674))?; s33 = { let value = (1_i64); rt.add(s33, value, At(12652, 12663))? };
s31 = { let value = (1_i64); rt.add(s31, value, At(12664, 12672))? };
 }
if (s33 != s32) { s8 = { let value = (1_i64); rt.add(s8, value, At(12710, 12722))? };
continue;
 }
 }
s8 = s31;
s28 = true;
break;
 }
if ((s30.text() == "\\") && !(s21)) { s8 = { let value = (1_i64); rt.add(s8, value, At(12880, 12892))? };
if (s8 >= s3.borrow().count()) { break;
 }
let mut s34 = match s3.borrow().get(s8) { Some(value) => value.to_owned(), None => image.constant0.clone() };
if !(matches!(s34.text(), "\\" | "\"" | "'" | "n" | "r" | "t" | "0" | "x" | "u" | "\n" | "\r")) { match { let a0 = s0; let a1 = s9; let a2 = "unsupported Rust escape"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(13077, 13130))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(13077, 13130))) };
 }
if (s34.text() == "\n") { s9 = { let value = (1_i64); rt.add(s9, value, At(13165, 13174))? };
 }
if ((s22.text() == "'") && matches!(s34.text(), "\n" | "\r")) { match { let a0 = s0; let a1 = s16; let a2 = "newline in character escape"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(13238, 13301))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(13238, 13301))) };
 }
if (s34.text() == "u") { if (s11.text() == "b") { match { let a0 = s0; let a1 = s9; let a2 = "Unicode escape in byte literal"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(13369, 13429))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(13369, 13429))) };
 }
if (match s3.borrow().get(rt.add(s8, (1_i64), At(13460, 13470))?) { Some(value) => value.text(), None => "" } != "{") { match { let a0 = s0; let a1 = s9; let a2 = "malformed Unicode escape"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(13488, 13542))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(13488, 13542))) };
 }
s8 = { let value = (2_i64); rt.add(s8, value, At(13559, 13571))? };
let mut s35 = (0_i64);
let mut s36 = (0_i64);
while ((s8 < s3.borrow().count()) && (match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } != "}")) { rt.poll(At(13643, 14091))?; let mut s37 = match s3.borrow().get(s8) { Some(value) => value.to_owned(), None => image.constant0.clone() };
if (s37.text() != "_") { if !(text_in(s37.text(), "0123456789abcdefABCDEF")) { match { let a0 = s0; let a1 = s9; let a2 = "malformed Unicode escape"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(13856, 13910))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(13856, 13910))) };
 }
s35 = { let value = (1_i64); rt.add(s35, value, At(13931, 13943))? };
s36 = rt.add(rt.mul(s36, (16_i64), At(13970, 13981))?, match find("0123456789abcdef", (rt.lower(s37.text(), At(14009, 14022))?).borrow().text()) { None => (0_i64), Some(value) => { let s38 = value; s38 } }, At(13970, 14029))?;
 }
s8 = { let value = (1_i64); rt.add(s8, value, At(14064, 14076))? };
 }
if (((match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } != "}") || (s35 == (0_i64))) || (s35 > (6_i64))) { match { let a0 = s0; let a1 = s16; let a2 = "malformed Unicode escape"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(14173, 14233))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(14173, 14233))) };
 }
if ((s36 > (1114111_i64)) || ((s36 >= (55296_i64)) && (s36 <= (57343_i64)))) { match { let a0 = s0; let a1 = s9; let a2 = "invalid Unicode scalar escape"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(14313, 14372))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(14313, 14372))) };
 }
 } else if (s34.text() == "x") { for mut s39 in [(1_i64), (2_i64)] { rt.poll(At(14427, 14661))?; let mut s40 = match s3.borrow().get(rt.add(s8, s39, At(14488, 14503))?) { Some(value) => value.to_owned(), None => image.constant0.clone() };
if ((s40.text() == "") || !(text_in(s40.text(), "0123456789abcdefABCDEF"))) { match { let a0 = s0; let a1 = s9; let a2 = "malformed hexadecimal escape"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(14585, 14643))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(14585, 14643))) };
 }
 }
if (((s11.text() != "b") && (s11.text() != "c")) && text_in((rt.lower(match s3.borrow().get(rt.add(s8, (1_i64), At(14728, 14738))?) { Some(value) => value.text(), None => "" }, At(14717, 14754))?).borrow().text(), "89abcdef")) { match { let a0 = s0; let a1 = s9; let a2 = "non-ASCII hexadecimal escape"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(14771, 14829))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(14771, 14829))) };
 }
s8 = { let value = (2_i64); rt.add(s8, value, At(14846, 14858))? };
 }
s8 = { let value = (1_i64); rt.add(s8, value, At(14884, 14896))? };
s29 = { let value = (1_i64); rt.add(s29, value, At(14908, 14921))? };
continue;
 }
if ((s11.text() == "b") && ((s30.text().len() as i64) > (1_i64))) { match { let a0 = s0; let a1 = s9; let a2 = "non-ASCII byte literal"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(15009, 15061))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(15009, 15061))) };
 }
if (s30.text() == "\n") { if (s22.text() == "'") { match { let a0 = s0; let a1 = s16; let a2 = "newline in character literal"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(15127, 15191))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(15127, 15191))) };
 }
s9 = { let value = (1_i64); rt.add(s9, value, At(15206, 15216))? };
 }
s29 = { let value = (1_i64); rt.add(s29, value, At(15238, 15251))? };
s8 = { let value = (1_i64); rt.add(s8, value, At(15261, 15273))? };
 }
if !(s28) { match { let a0 = s0; let a1 = s16; let a2 = "unterminated Rust literal"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(15305, 15366))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(15305, 15366))) };
 }
if ((s22.text() == "'") && (s29 != (1_i64))) { match { let a0 = s0; let a1 = s16; let a2 = "invalid character literal"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(15416, 15477))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(15416, 15477))) };
 }
 } else { s8 = { let value = (1_i64); rt.add(s8, value, At(15503, 15515))? };
if { let a0 = s11.text(); xsh_ident_start(rt, image, a0) }? { while { let a0 = match s3.borrow().get(s8) { Some(value) => value.text(), None => "" }; xsh_ident_part(rt, image, a0) }? { rt.poll(At(15559, 15616))?; s8 = { let value = (1_i64); rt.add(s8, value, At(15603, 15614))? };
 }
 }
 }
{ let item = { let f0 = rt.byte_slice(s1, rt.list_at(s7.borrow(), s15, At(15672, 15686))?.int(), rt.sub(rt.list_at(s7.borrow(), s8, At(15696, 15711))?.int(), rt.list_at(s7.borrow(), s15, At(15714, 15728))?.int(), At(15696, 15728))?, At(15654, 15729))?; let f1 = V::int(s15); let f2 = V::int(s8); let f3 = V::int(s16); let f4 = V::int(s9); let f5 = V::bool(s23); image.shape0.record([f2, f4, f3, f5, f1, f0]) }; rt.list_push(&mut s10, item); }
 }
 }
s10 };
let mut s45 = V::empty_list();
let mut s46 = (0_i64);
let mut s47 = V::empty_map();
let mut s48 = (0_i64);
{ let list = s44.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(15904, 16568))?; position += 1; let mut s49 = value; if (!(image.shape0.field(s49, 3, At(15934, 15946), rt)?.bool()) && matches!(image.shape0.field(s49, 5, At(15951, 15960), rt)?.text(), "(" | "[" | "{")) { if (s46 < s45.borrow().count()) { { let key = s46; let value = V::int(s48); rt.list_store(&mut s45, key, value, At(16013, 16033))?; }
 } else { { let item = V::int(s48); rt.list_push(&mut s45, item); }
 }
s46 = { let value = (1_i64); rt.add(s46, value, At(16068, 16079))? };
 }
if (!(image.shape0.field(s49, 3, At(16094, 16106), rt)?.bool()) && matches!(image.shape0.field(s49, 5, At(16111, 16120), rt)?.text(), ")" | "]" | "}")) { if (s46 == (0_i64)) { match { let a0 = s0; let a1 = image.shape0.field(s49, 2, At(16185, 16194), rt)?.int(); let a2 = "unmatched closing delimiter"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(16164, 16226))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(16164, 16226))) };
 }
let mut s50 = rt.list_at(s45.borrow(), rt.sub(s46, (1_i64), At(16255, 16264))?, At(16249, 16265))?.int();
let mut s51 = (if (image.shape0.field(s49, 5, At(16290, 16299), rt)?.text() == ")") { { image.constant1.clone() } } else if (image.shape0.field(s49, 5, At(16323, 16332), rt)?.text() == "]") { { image.constant2.clone() } } else { { image.constant3.clone() } });
if (image.shape0.field(rt.list_at(s44.borrow(), s50, At(16370, 16385))?, 5, At(16370, 16390), rt)?.text() != s51.text()) { match { let a0 = s0; let a1 = image.shape0.field(s49, 2, At(16426, 16435), rt)?.int(); let a2 = "mismatched Rust delimiters"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(16405, 16466))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(16405, 16466))) };
 }
{ let key = s50; let value = V::int(s48); rt.int_map_store(&mut s47, key, value); }
{ let key = s48; let value = V::int(s50); rt.int_map_store(&mut s47, key, value); }
s46 = { let value = (1_i64); rt.sub(s46, value, At(16533, 16544))? };
 }
s48 = { let value = (1_i64); rt.add(s48, value, At(16554, 16565))? };
 } }
if (s46 > (0_i64)) { match { let a0 = s0; let a1 = image.shape0.field(rt.list_at(s44.borrow(), rt.list_at(s45.borrow(), (0_i64), At(16614, 16622))?.int(), At(16607, 16623))?, 2, At(16607, 16628), rt)?.int(); let a2 = "unclosed Rust delimiter"; xsh_invalid(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "invalid", At(16586, 16656))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(16586, 16656))) };
 }
let mut s52 = (if (s1 == "") { { (0_i64) } } else { { rt.sub(s9, (if s1.ends_with("\n") { { (1_i64) } } else { { (0_i64) } }), At(16705, 16756))? } });
let mut s53 = V::empty_list();
let mut s54 = (0_i64);
{ let list = s44.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(16811, 16911))?; position += 1; let mut s55 = value; if matches!(image.shape0.field(s55, 5, At(16840, 16850), rt)?.text(), "#" | "{" | "}" | "mod" | "fn" | "enum" | "match" | "macro_rules" | "instruction_schema" | "pattern_schema" | "pipeline_stage_schema" | "indexed_raw" | "indexed_decode" | "indexed_finish" | "indexed_optional_raw" | "ExplicitFrames" | "ArenaExprKind" | "ArenaStmtKind" | "ArenaPatternKind") { { let item = V::int(s54); rt.list_push(&mut s53, item); }
 }
s54 = { let value = (1_i64); rt.add(s54, value, At(16891, 16908))? };
 } }
return Ok({ let f0 = s44; let f1 = s47; let f2 = s53; let f3 = V::int(s3.borrow().count()); let f4 = V::int(s52); image.shape1.record([f4, f2, f1, f3, f0]) });
}

pub fn xsh_invalid(rt: &mut Runtime<'_>, image: &Image, s0: &str, s1: i64, s2: &str) -> Result<(), Exit> {
return Err::<(), Exit>({ let s4 = V::str(s0); { let s5 = s1; { let s6 = V::str(s2); raise("MetricError", "MetricError", "Invalid", vec![("path", s4), ("line", V::int(s5)), ("detail", s6)]) } } });
}

pub fn xsh_ident_part(rt: &mut Runtime<'_>, image: &Image, s0: &str) -> Result<bool, Exit> {
return Ok(((s0 != "") && (text_in(s0, "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_0123456789") || ((s0.len() as i64) > (1_i64)))));
}

pub fn xsh_ident_start(rt: &mut Runtime<'_>, image: &Image, s0: &str) -> Result<bool, Exit> {
return Ok(((s0 != "") && (text_in(s0, "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_") || ((s0.len() as i64) > (1_i64)))));
}
