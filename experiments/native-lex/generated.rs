use xsh::native_lex::{
    At, Boundary, BoundaryReturn, Exit, Native, R, Requirement, Runtime, Shape, V, byte_at, count_chars, error_value, failure, find,
    ord, parse_int, present, raise, raise_value, same, text_in, unwrap,
};

pub struct Image {
    shape0: Shape<6>,
    shape1: Shape<5>,
    constants: Vec<V>,
}

impl Image {
    pub fn new(rt: &Runtime<'_>) -> Result<Self, String> {
        let shape0 = rt.shape(["end", "last_line", "line", "literal", "start", "text"]);
        let shape1 = rt.shape(["lines", "marks", "mates", "size", "tokens"]);
        let mut constants = Vec::with_capacity(4);
        constants.push(V::str(""));
        constants.push(V::str("("));
        constants.push(V::str("["));
        constants.push(V::str("{"));
        Ok(Self {
            shape0,
            shape1,
            constants,
        })
    }
}

fn xsh_0_ident_start(rt: &mut Runtime<'_>, image: &Image, s0: &str) -> Result<bool, Exit> {
return Ok(((s0 != "") && (text_in(s0, "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_") || ((s0.len() as i64) > (1_i64)))));
}

fn xsh_2_ident_part(rt: &mut Runtime<'_>, image: &Image, s0: &str) -> Result<bool, Exit> {
return Ok(((s0 != "") && (text_in(s0, "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_0123456789") || ((s0.len() as i64) > (1_i64)))));
}

fn xsh_3_invalid(rt: &mut Runtime<'_>, image: &Image, s0: &str, s1: i64, s2: &str) -> Result<(), Exit> {
return Err::<(), Exit>({ let s4 = V::str(s0); { let s5 = s1; { let s6 = V::str(s2); raise("MetricError", "MetricError", "Invalid", vec![("path", s4), ("line", V::int(s5)), ("detail", s6)]) } } });
}

fn xsh_6_lex_scalars(rt: &mut Runtime<'_>, image: &Image, s0: &str, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, "");
let mut s4 = (0_i64);
let mut s7 = { let mut s5 = V::empty_list();
{ { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 9119, 9194))?; position += 1; let mut s6 = value; { let item = V::int(s4); rt.list_push(&mut s5, item); }
s4 = { let value = (s6.text().len() as i64); rt.add(s4, value, At(0, 9160, 9192))? };
 } }
{ let item = V::int(s4); rt.list_push(&mut s5, item); }
 }
s5 };
let mut s8 = (0_i64);
let mut s9 = (1_i64);
let mut s44 = { let mut s10 = V::empty_list();
{ while (s8 < s3.borrow().count()) { rt.poll_while(At(0, 9295, 15814))?; let mut s11 = match s3.borrow().get(s8) { Some(value) => value.to_owned(), None => image.constants[0].clone() };
let mut s12 = match s3.borrow().get(rt.add(s8, (1_i64), At(0, 9395, 9405))?) { Some(value) => value.to_owned(), None => image.constants[0].clone() };
if matches!(s11.text(), " " | "\t" | "\r" | "\n") { if (s11.text() == "\n") { s9 = { let value = (1_i64); rt.add(s9, value, At(0, 9488, 9497))? };
 }
s8 = { let value = (1_i64); rt.add(s8, value, At(0, 9508, 9520))? };
continue;
 }
if ((s11.text() == "/") && (s12.text() == "/")) { while ((s8 < s3.borrow().count()) && (match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } != "\n")) { rt.poll_while(At(0, 9595, 9675))?; s8 = { let value = (1_i64); rt.add(s8, value, At(0, 9662, 9673))? };
 }
continue;
 }
if ((s11.text() == "/") && (s12.text() == "*")) { let mut s13 = s9;
s8 = { let value = (2_i64); rt.add(s8, value, At(0, 9781, 9793))? };
let mut s14 = (1_i64);
while ((s8 < s3.borrow().count()) && (s14 > (0_i64))) { rt.poll_while(At(0, 9823, 10173))?; if ((match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } == "/") && (match s3.borrow().get(rt.add(s8, (1_i64), At(0, 9927, 9937))?) { Some(value) => value.text(), None => "" } == "*")) { s14 = { let value = (1_i64); rt.add(s14, value, At(0, 9955, 9966))? };
s8 = { let value = (2_i64); rt.add(s8, value, At(0, 9967, 9978))? };
 } else if ((match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } == "*") && (match s3.borrow().get(rt.add(s8, (1_i64), At(0, 10037, 10047))?) { Some(value) => value.text(), None => "" } == "/")) { s14 = { let value = (1_i64); rt.sub(s14, value, At(0, 10065, 10076))? };
s8 = { let value = (2_i64); rt.add(s8, value, At(0, 10077, 10088))? };
 } else { if (match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } == "\n") { s9 = { let value = (1_i64); rt.add(s9, value, At(0, 10137, 10146))? };
 }
s8 = { let value = (1_i64); rt.add(s8, value, At(0, 10150, 10161))? };
 }
 }
if (s14 != (0_i64)) { match { let a0 = s0; let a1 = s13; let a2 = "unterminated block comment"; let prior = rt.enter_call(3, At(0, 10198, 10260)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 10198, 10260))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 10198, 10260))) };
 }
continue;
 }
let mut s15 = s8;
let mut s16 = s9;
if (((s11.text() == "r") && (s12.text() == "#")) && { let a0 = match s3.borrow().get(rt.add(s8, (2_i64), At(0, 10407, 10417))?) { Some(value) => value.text(), None => "" }; let prior = rt.enter_call(0, At(0, 10385, 10425)); let result = xsh_0_ident_start(rt, image, a0); rt.leave_call(prior); result }?) { s8 = { let value = (3_i64); rt.add(s8, value, At(0, 10436, 10448))? };
while { let a0 = match s3.borrow().get(s8) { Some(value) => value.text(), None => "" }; let prior = rt.enter_call(2, At(0, 10462, 10497)); let result = xsh_2_ident_part(rt, image, a0); rt.leave_call(prior); result }? { rt.poll_while(At(0, 10456, 10513))?; s8 = { let value = (1_i64); rt.add(s8, value, At(0, 10500, 10511))? };
 }
{ let item = { let f0 = rt.byte_slice(s1, rt.list_at(s7.borrow(), s15, At(0, 10553, 10567))?.int(), rt.sub(rt.list_at(s7.borrow(), s8, At(0, 10577, 10592))?.int(), rt.list_at(s7.borrow(), s15, At(0, 10595, 10609))?.int(), At(0, 10577, 10609))?, At(0, 10535, 10610))?; let f1 = V::int(s15); let f2 = V::int(s8); let f3 = V::int(s16); let f4 = V::int(s9); let f5 = V::bool(false); image.shape0.record([f2, f4, f3, f5, f1, f0]) }; rt.list_push(&mut s10, item); }
continue;
 }
let mut s20 = s8;
let mut s21 = false;
if (matches!(s11.text(), "b" | "c") && matches!(s12.text(), "\"" | "'")) { s20 = { let value = (1_i64); rt.add(s20, value, At(0, 10819, 10829))? };
 }
if ((s11.text() == "r") || (matches!(s11.text(), "b" | "c") && (s12.text() == "r"))) { s20 = rt.add(s8, (if (s11.text() == "r") { { (1_i64) } } else { { (2_i64) } }), At(0, 10917, 10962))?;
while (match s3.borrow().get(s20) { Some(value) => value.text(), None => "" } == "#") { rt.poll_while(At(0, 10971, 11023))?; s20 = { let value = (1_i64); rt.add(s20, value, At(0, 11011, 11021))? };
 }
if (match s3.borrow().get(s20) { Some(value) => value.text(), None => "" } == "\"") { s21 = true;
 } else { s20 = s8;
 }
 }
let mut s22 = match s3.borrow().get(s20) { Some(value) => value.to_owned(), None => image.constants[0].clone() };
if (((s11.text() == "c") && (s20 > s8)) && (s22.text() == "'")) { match { let a0 = s0; let a1 = s9; let a2 = "C character literal is unsupported"; let prior = rt.enter_call(3, At(0, 11226, 11290)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 11226, 11290))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11226, 11290))) };
 }
if (s21 && (rt.sub(rt.sub(s20, s15, At(0, 11310, 11323))?, (if (s11.text() == "r") { { (1_i64) } } else { { (2_i64) } }), At(0, 11310, 11362))? > (255_i64))) { match { let a0 = s0; let a1 = s9; let a2 = "too many raw literal delimiters"; let prior = rt.enter_call(3, At(0, 11371, 11432)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 11371, 11432))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11371, 11432))) };
 }
let mut s23 = ((s22.text() == "\"") || ((s20 > s8) && (s22.text() == "'")));
if ((s22.text() == "'") && (s20 == s8)) { if { let a0 = s12.text(); let prior = rt.enter_call(0, At(0, 11662, 11679)); let result = xsh_0_ident_start(rt, image, a0); rt.leave_call(prior); result }? { let mut s24 = rt.add(s8, (2_i64), At(0, 11702, 11712))?;
while { let a0 = match s3.borrow().get(s24) { Some(value) => value.text(), None => "" }; let prior = rt.enter_call(2, At(0, 11729, 11761)); let result = xsh_2_ident_part(rt, image, a0); rt.leave_call(prior); result }? { rt.poll_while(At(0, 11723, 11774))?; s24 = { let value = (1_i64); rt.add(s24, value, At(0, 11764, 11772))? };
 }
if (match s3.borrow().get(s24) { Some(value) => value.text(), None => "" } != "'") { s8 = s24;
{ let item = { let f0 = rt.byte_slice(s1, rt.list_at(s7.borrow(), s15, At(0, 11888, 11902))?.int(), rt.sub(rt.list_at(s7.borrow(), s8, At(0, 11912, 11927))?.int(), rt.list_at(s7.borrow(), s15, At(0, 11930, 11944))?.int(), At(0, 11912, 11944))?, At(0, 11870, 11945))?; let f1 = V::int(s15); let f2 = V::int(s8); let f3 = V::int(s16); let f4 = V::int(s9); let f5 = V::bool(false); image.shape0.record([f2, f4, f3, f5, f1, f0]) }; rt.list_push(&mut s10, item); }
continue;
 }
if (s24 != rt.add(s8, (2_i64), At(0, 12078, 12088))?) { match { let a0 = s0; let a1 = s9; let a2 = "multi-character Rust character literal"; let prior = rt.enter_call(3, At(0, 12091, 12159)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 12091, 12159))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12091, 12159))) };
 }
 }
s23 = true;
 }
if s23 { s8 = rt.add(s20, (1_i64), At(0, 12239, 12248))?;
let mut s28 = false;
let mut s29 = (0_i64);
while (s8 < s3.borrow().count()) { rt.poll_while(At(0, 12308, 15280))?; let mut s30 = match s3.borrow().get(s8) { Some(value) => value.to_owned(), None => image.constants[0].clone() };
if (s30.text() == s22.text()) { let mut s31 = rt.add(s8, (1_i64), At(0, 12439, 12449))?;
if s21 { let mut s32 = rt.sub(rt.sub(s20, s15, At(0, 12498, 12511))?, (if (s11.text() == "r") { { (1_i64) } } else { { (2_i64) } }), At(0, 12498, 12550))?;
let mut s33 = (0_i64);
while ((s33 < s32) && (match s3.borrow().get(s31) { Some(value) => value.text(), None => "" } == "#")) { rt.poll_while(At(0, 12593, 12672))?; s33 = { let value = (1_i64); rt.add(s33, value, At(0, 12650, 12661))? };
s31 = { let value = (1_i64); rt.add(s31, value, At(0, 12662, 12670))? };
 }
if (s33 != s32) { s8 = { let value = (1_i64); rt.add(s8, value, At(0, 12708, 12720))? };
continue;
 }
 }
s8 = s31;
s28 = true;
break;
 }
if ((s30.text() == "\\") && !(s21)) { s8 = { let value = (1_i64); rt.add(s8, value, At(0, 12878, 12890))? };
if (s8 >= s3.borrow().count()) { break;
 }
let mut s34 = match s3.borrow().get(s8) { Some(value) => value.to_owned(), None => image.constants[0].clone() };
if !(matches!(s34.text(), "\\" | "\"" | "'" | "n" | "r" | "t" | "0" | "x" | "u" | "\n" | "\r")) { match { let a0 = s0; let a1 = s9; let a2 = "unsupported Rust escape"; let prior = rt.enter_call(3, At(0, 13075, 13128)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 13075, 13128))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 13075, 13128))) };
 }
if (s34.text() == "\n") { s9 = { let value = (1_i64); rt.add(s9, value, At(0, 13163, 13172))? };
 }
if ((s22.text() == "'") && matches!(s34.text(), "\n" | "\r")) { match { let a0 = s0; let a1 = s16; let a2 = "newline in character escape"; let prior = rt.enter_call(3, At(0, 13236, 13299)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 13236, 13299))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 13236, 13299))) };
 }
if (s34.text() == "u") { if (s11.text() == "b") { match { let a0 = s0; let a1 = s9; let a2 = "Unicode escape in byte literal"; let prior = rt.enter_call(3, At(0, 13367, 13427)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 13367, 13427))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 13367, 13427))) };
 }
if (match s3.borrow().get(rt.add(s8, (1_i64), At(0, 13458, 13468))?) { Some(value) => value.text(), None => "" } != "{") { match { let a0 = s0; let a1 = s9; let a2 = "malformed Unicode escape"; let prior = rt.enter_call(3, At(0, 13486, 13540)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 13486, 13540))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 13486, 13540))) };
 }
s8 = { let value = (2_i64); rt.add(s8, value, At(0, 13557, 13569))? };
let mut s35 = (0_i64);
let mut s36 = (0_i64);
while ((s8 < s3.borrow().count()) && (match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } != "}")) { rt.poll_while(At(0, 13641, 14089))?; let mut s37 = match s3.borrow().get(s8) { Some(value) => value.to_owned(), None => image.constants[0].clone() };
if (s37.text() != "_") { if !(text_in(s37.text(), "0123456789abcdefABCDEF")) { match { let a0 = s0; let a1 = s9; let a2 = "malformed Unicode escape"; let prior = rt.enter_call(3, At(0, 13854, 13908)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 13854, 13908))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 13854, 13908))) };
 }
s35 = { let value = (1_i64); rt.add(s35, value, At(0, 13929, 13941))? };
s36 = rt.add(rt.mul(s36, (16_i64), At(0, 13968, 13979))?, match find("0123456789abcdef", (rt.lower(s37.text(), At(0, 14007, 14020))?).borrow().text()) { None => (0_i64), Some(value) => { let s38 = value; s38 } }, At(0, 13968, 14027))?;
 }
s8 = { let value = (1_i64); rt.add(s8, value, At(0, 14062, 14074))? };
 }
if (((match s3.borrow().get(s8) { Some(value) => value.text(), None => "" } != "}") || (s35 == (0_i64))) || (s35 > (6_i64))) { match { let a0 = s0; let a1 = s16; let a2 = "malformed Unicode escape"; let prior = rt.enter_call(3, At(0, 14171, 14231)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 14171, 14231))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 14171, 14231))) };
 }
if ((s36 > (1114111_i64)) || ((s36 >= (55296_i64)) && (s36 <= (57343_i64)))) { match { let a0 = s0; let a1 = s9; let a2 = "invalid Unicode scalar escape"; let prior = rt.enter_call(3, At(0, 14311, 14370)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 14311, 14370))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 14311, 14370))) };
 }
 } else if (s34.text() == "x") { for mut s39 in [(1_i64), (2_i64)] { rt.poll(At(0, 14425, 14659))?; let mut s40 = match s3.borrow().get(rt.add(s8, s39, At(0, 14486, 14501))?) { Some(value) => value.to_owned(), None => image.constants[0].clone() };
if ((s40.text() == "") || !(text_in(s40.text(), "0123456789abcdefABCDEF"))) { match { let a0 = s0; let a1 = s9; let a2 = "malformed hexadecimal escape"; let prior = rt.enter_call(3, At(0, 14583, 14641)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 14583, 14641))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 14583, 14641))) };
 }
 }
if (((s11.text() != "b") && (s11.text() != "c")) && text_in((rt.lower(match s3.borrow().get(rt.add(s8, (1_i64), At(0, 14726, 14736))?) { Some(value) => value.text(), None => "" }, At(0, 14715, 14752))?).borrow().text(), "89abcdef")) { match { let a0 = s0; let a1 = s9; let a2 = "non-ASCII hexadecimal escape"; let prior = rt.enter_call(3, At(0, 14769, 14827)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 14769, 14827))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 14769, 14827))) };
 }
s8 = { let value = (2_i64); rt.add(s8, value, At(0, 14844, 14856))? };
 }
s8 = { let value = (1_i64); rt.add(s8, value, At(0, 14882, 14894))? };
s29 = { let value = (1_i64); rt.add(s29, value, At(0, 14906, 14919))? };
continue;
 }
if ((s11.text() == "b") && ((s30.text().len() as i64) > (1_i64))) { match { let a0 = s0; let a1 = s9; let a2 = "non-ASCII byte literal"; let prior = rt.enter_call(3, At(0, 15007, 15059)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 15007, 15059))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 15007, 15059))) };
 }
if (s30.text() == "\n") { if (s22.text() == "'") { match { let a0 = s0; let a1 = s16; let a2 = "newline in character literal"; let prior = rt.enter_call(3, At(0, 15125, 15189)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 15125, 15189))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 15125, 15189))) };
 }
s9 = { let value = (1_i64); rt.add(s9, value, At(0, 15204, 15214))? };
 }
s29 = { let value = (1_i64); rt.add(s29, value, At(0, 15236, 15249))? };
s8 = { let value = (1_i64); rt.add(s8, value, At(0, 15259, 15271))? };
 }
if !(s28) { match { let a0 = s0; let a1 = s16; let a2 = "unterminated Rust literal"; let prior = rt.enter_call(3, At(0, 15303, 15364)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 15303, 15364))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 15303, 15364))) };
 }
if ((s22.text() == "'") && (s29 != (1_i64))) { match { let a0 = s0; let a1 = s16; let a2 = "invalid character literal"; let prior = rt.enter_call(3, At(0, 15414, 15475)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 15414, 15475))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 15414, 15475))) };
 }
 } else { s8 = { let value = (1_i64); rt.add(s8, value, At(0, 15501, 15513))? };
if { let a0 = s11.text(); let prior = rt.enter_call(0, At(0, 15524, 15544)); let result = xsh_0_ident_start(rt, image, a0); rt.leave_call(prior); result }? { while { let a0 = match s3.borrow().get(s8) { Some(value) => value.text(), None => "" }; let prior = rt.enter_call(2, At(0, 15563, 15598)); let result = xsh_2_ident_part(rt, image, a0); rt.leave_call(prior); result }? { rt.poll_while(At(0, 15557, 15614))?; s8 = { let value = (1_i64); rt.add(s8, value, At(0, 15601, 15612))? };
 }
 }
 }
{ let item = { let f0 = rt.byte_slice(s1, rt.list_at(s7.borrow(), s15, At(0, 15670, 15684))?.int(), rt.sub(rt.list_at(s7.borrow(), s8, At(0, 15694, 15709))?.int(), rt.list_at(s7.borrow(), s15, At(0, 15712, 15726))?.int(), At(0, 15694, 15726))?, At(0, 15652, 15727))?; let f1 = V::int(s15); let f2 = V::int(s8); let f3 = V::int(s16); let f4 = V::int(s9); let f5 = V::bool(s23); image.shape0.record([f2, f4, f3, f5, f1, f0]) }; rt.list_push(&mut s10, item); }
 }
 }
s10 };
let mut s45 = V::empty_list();
let mut s46 = (0_i64);
let mut s47 = V::empty_map();
let mut s48 = (0_i64);
{ let list = s44.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 15902, 16566))?; position += 1; let mut s49 = value; if (!(image.shape0.field(s49, 3, At(0, 15932, 15944))?.bool()) && matches!(image.shape0.field(s49, 5, At(0, 15949, 15958))?.text(), "(" | "[" | "{")) { if (s46 < s45.borrow().count()) { { let key = s46; let value = V::int(s48); rt.list_store(&mut s45, key, value, At(0, 16011, 16031))?; }
 } else { { let item = V::int(s48); rt.list_push(&mut s45, item); }
 }
s46 = { let value = (1_i64); rt.add(s46, value, At(0, 16066, 16077))? };
 }
if (!(image.shape0.field(s49, 3, At(0, 16092, 16104))?.bool()) && matches!(image.shape0.field(s49, 5, At(0, 16109, 16118))?.text(), ")" | "]" | "}")) { if (s46 == (0_i64)) { match { let a0 = s0; let a1 = image.shape0.field(s49, 2, At(0, 16183, 16192))?.int(); let a2 = "unmatched closing delimiter"; let prior = rt.enter_call(3, At(0, 16162, 16224)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 16162, 16224))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16162, 16224))) };
 }
let mut s50 = rt.list_at(s45.borrow(), rt.sub(s46, (1_i64), At(0, 16253, 16262))?, At(0, 16247, 16263))?.int();
let mut s51 = (if (image.shape0.field(s49, 5, At(0, 16288, 16297))?.text() == ")") { { image.constants[1].clone() } } else if (image.shape0.field(s49, 5, At(0, 16321, 16330))?.text() == "]") { { image.constants[2].clone() } } else { { image.constants[3].clone() } });
if (image.shape0.field(rt.list_at(s44.borrow(), s50, At(0, 16368, 16383))?, 5, At(0, 16368, 16388))?.text() != s51.text()) { match { let a0 = s0; let a1 = image.shape0.field(s49, 2, At(0, 16424, 16433))?.int(); let a2 = "mismatched Rust delimiters"; let prior = rt.enter_call(3, At(0, 16403, 16464)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 16403, 16464))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16403, 16464))) };
 }
{ let key = s50; let value = V::int(s48); rt.int_map_store(&mut s47, key, value); }
{ let key = s48; let value = V::int(s50); rt.int_map_store(&mut s47, key, value); }
s46 = { let value = (1_i64); rt.sub(s46, value, At(0, 16531, 16542))? };
 }
s48 = { let value = (1_i64); rt.add(s48, value, At(0, 16552, 16563))? };
 } }
if (s46 > (0_i64)) { match { let a0 = s0; let a1 = image.shape0.field(rt.list_at(s44.borrow(), rt.list_at(s45.borrow(), (0_i64), At(0, 16612, 16620))?.int(), At(0, 16605, 16621))?, 2, At(0, 16605, 16626))?.int(); let a2 = "unclosed Rust delimiter"; let prior = rt.enter_call(3, At(0, 16584, 16654)); let result = xsh_3_invalid(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 3, At(0, 16584, 16654))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16584, 16654))) };
 }
let mut s52 = (if (s1 == "") { { (0_i64) } } else { { rt.sub(s9, (if s1.ends_with("\n") { { (1_i64) } } else { { (0_i64) } }), At(0, 16703, 16754))? } });
let mut s53 = (0_i64);
let mut s56 = { let mut s54 = V::empty_list();
{ { let list = s44.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 16818, 16917))?; position += 1; let mut s55 = value; if matches!(image.shape0.field(s55, 5, At(0, 16869, 16879))?.text(), "#" | "{" | "}" | "mod" | "fn" | "enum" | "match" | "macro_rules" | "instruction_schema" | "pattern_schema" | "pipeline_stage_schema" | "indexed_raw" | "indexed_decode" | "indexed_finish" | "indexed_optional_raw" | "ExplicitFrames" | "ArenaExprKind" | "ArenaStmtKind" | "ArenaPatternKind") { { let item = V::int(s53); rt.list_push(&mut s54, item); }
 }
s53 = { let value = (1_i64); rt.add(s53, value, At(0, 16895, 16912))? };
 } }
 }
s54 };
return Ok({ let f0 = s44; let f1 = s47; let f2 = s56; let f3 = V::int(s3.borrow().count()); let f4 = V::int(s52); image.shape1.record([f4, f2, f1, f3, f0]) });
}

pub const NATIVE: &[Native<Image>] = &[
    Native { index: 0, name: "ident_start", depth: 1, fallible: false, run: |rt, image, args| xsh_0_ident_start(rt, image, args.at(0).text()).map(V::bool), boundaries: &[] },
    Native { index: 2, name: "ident_part", depth: 1, fallible: false, run: |rt, image, args| xsh_2_ident_part(rt, image, args.at(0).text()).map(V::bool), boundaries: &[] },
    Native { index: 3, name: "invalid", depth: 1, fallible: true, run: |rt, image, args| xsh_3_invalid(rt, image, args.at(0).text(), args.at(1).int(), args.at(2).text()).map(|()| V::unit()), boundaries: &[] },
    Native { index: 6, name: "lex_scalars", depth: 2, fallible: true, run: |rt, image, args| xsh_6_lex_scalars(rt, image, args.at(0).text(), args.at(1).text()), boundaries: &[] },
];
