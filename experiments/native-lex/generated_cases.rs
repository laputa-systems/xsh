use xsh::native_lex::{
    At, Exit, Native, R, Requirement, Runtime, Shape, V, byte_at, count_chars, error_value, failure, find,
    ord, parse_int, present, raise, raise_value, same, text_in, unwrap,
};

pub struct Image {
    shape0: Shape<5>,
    shape1: Shape<2>,
    shape2: Shape<5>,
    shape3: Shape<3>,
    shape4: Shape<2>,
    shape5: Shape<4>,
    shape6: Shape<2>,
    shape7: Shape<2>,
    shape8: Shape<2>,
    constants: Vec<V>,
    checks: Vec<Requirement>,
}

impl Image {
    pub fn new(rt: &Runtime<'_>) -> Result<Self, String> {
        let shape0 = rt.shape(["after", "before", "counts", "kept", "total"]);
        let shape1 = rt.shape(["first", "second"]);
        let shape2 = rt.shape(["name", "note", "seen", "size", "start"]);
        let shape3 = rt.shape(["at", "next", "text"]);
        let shape4 = rt.shape(["left", "right"]);
        let shape5 = rt.shape(["flag", "left", "right", "word"]);
        let shape6 = rt.shape(["first", "rows"]);
        let shape7 = rt.shape(["extra", "left"]);
        let shape8 = rt.shape(["at", "name"]);
        let mut constants = Vec::with_capacity(75);
        constants.push(V::str("low"));
        constants.push(V::str("none"));
        constants.push(rt.prepared(25, 408)?);
        constants.push(rt.prepared(25, 415)?);
        constants.push(V::int(3_i64));
        constants.push(rt.prepared(25, 405)?);
        constants.push(V::str("moved"));
        constants.push(V::str("empty"));
        constants.push(V::str("short"));
        constants.push(V::str("long"));
        constants.push(rt.prepared(28, 449)?);
        constants.push(V::str("same"));
        constants.push(V::str("other"));
        constants.push(rt.prepared(28, 466)?);
        constants.push(rt.prepared(28, 469)?);
        constants.push(rt.prepared(29, 500)?);
        constants.push(rt.prepared(31, 565)?);
        constants.push(rt.prepared(35, 719)?);
        constants.push(rt.prepared(35, 727)?);
        constants.push(rt.prepared(37, 765)?);
        constants.push(V::str("zero"));
        constants.push(V::str("not JSON"));
        constants.push(V::str("not a text"));
        constants.push(V::str("+"));
        constants.push(V::str(""));
        constants.push(rt.prepared(46, 1036)?);
        constants.push(rt.prepared(46, 1043)?);
        constants.push(rt.prepared(46, 1050)?);
        constants.push(V::str("long list item"));
        constants.push(rt.prepared(59, 1261)?);
        constants.push(V::list(vec![V::int(1_i64), V::int(2_i64), V::int(3_i64), V::int(4_i64), V::int(5_i64), V::int(6_i64)]));
        constants.push(V::int(2_i64));
        constants.push(V::str("default"));
        constants.push(V::str("\"text\""));
        constants.push(rt.prepared(62, 1345)?);
        constants.push(V::bytes(&[97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120, 121, 122, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57]));
        constants.push(V::str("little"));
        constants.push(V::str("big"));
        constants.push(V::bytes(&[110, 111, 110, 101]));
        constants.push(V::bytes(&[102, 97, 108, 108, 98, 97, 99, 107]));
        constants.push(V::str("middle"));
        constants.push(V::bytes(&[111, 100, 100]));
        constants.push(V::list(vec![V::int(5_i64), V::int(6_i64), V::int(7_i64)]));
        constants.push(V::bytes(&[45]));
        constants.push(V::bytes(&[90, 90]));
        constants.push(V::bytes(&[109, 105, 115, 115]));
        constants.push(V::bytes(&[122]));
        constants.push(V::bytes(&[105]));
        constants.push(V::bytes(&[106]));
        constants.push(rt.prepared(77, 2064)?);
        constants.push(rt.prepared(78, 2097)?);
        constants.push(rt.prepared(79, 2112)?);
        constants.push(rt.prepared(79, 2115)?);
        constants.push(rt.prepared(79, 2127)?);
        constants.push(V::str("diff"));
        constants.push(rt.prepared(79, 2137)?);
        constants.push(V::bytes(&[]));
        constants.push(V::bytes(&[120]));
        constants.push(V::bytes(&[97, 98, 99, 100]));
        constants.push(V::bytes(&[88, 89]));
        constants.push(V::list(vec![V::str("ab"), V::str("cd")]));
        constants.push(V::list(vec![V::int(5_i64), V::int(6_i64), V::int(7_i64), V::int(8_i64)]));
        constants.push(rt.prepared(88, 2517)?);
        constants.push(rt.prepared(88, 2529)?);
        constants.push(rt.prepared(88, 2539)?);
        constants.push(rt.prepared(88, 2545)?);
        constants.push(V::list(vec![V::int(10_i64), V::int(20_i64), V::int(30_i64)]));
        constants.push(V::bytes(&[97, 98, 99, 100, 101, 102]));
        constants.push(V::bytes(&[97, 98, 99]));
        constants.push(V::bytes(&[100, 101, 102]));
        constants.push(V::bytes(&[99, 100]));
        constants.push(V::bytes(&[122, 122]));
        constants.push(rt.prepared(89, 2702)?);
        constants.push(rt.prepared(89, 2711)?);
        constants.push(rt.prepared(89, 2751)?);
        let mut checks = Vec::with_capacity(3);
        checks.push(rt.requirement(40, 831)?);
        checks.push(rt.requirement(41, 852)?);
        checks.push(rt.requirement(62, 1336)?);
        Ok(Self {
            shape0,
            shape1,
            shape2,
            shape3,
            shape4,
            shape5,
            shape6,
            shape7,
            shape8,
            constants,
            checks,
        })
    }
}

fn xsh_0_case_copies(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, "");
let mut s4 = V::empty_list();
let mut s5 = (0_i64);
while (s5 < s3.borrow().count()) { rt.poll_while(At(0, 818, 879))?; { let item = V::int(s5); rt.list_push(&mut s4, item); }
s5 = { let value = (1_i64); rt.add(s5, value, At(0, 866, 877))? };
 }
if (s0 == (1_i64)) { { let key = rt.add(s5, (1_i64), At(0, 900, 910))?; let value = V::int(rt.add((9223372036854775807_i64), s5, At(0, 914, 942))?); rt.list_store(&mut s4, key, value, At(0, 894, 942))?; }
 }
if (s0 == (2_i64)) { { let key = rt.add((9223372036854775807_i64), s5, At(0, 965, 993))?; let value = V::int(rt.list_at(s4.borrow(), rt.add(s5, (1_i64), At(0, 1003, 1013))?, At(0, 997, 1014))?.int()); rt.list_store(&mut s4, key, value, At(0, 959, 1014))?; }
 }
if (s0 == (3_i64)) { s5 = rt.sub(rt.list_at(s4.borrow(), rt.add(s5, (1_i64), At(0, 1046, 1056))?, At(0, 1040, 1057))?.int(), rt.list_at(s4.borrow(), rt.add(s5, (2_i64), At(0, 1066, 1076))?, At(0, 1060, 1077))?.int(), At(0, 1040, 1077))?;
 }
let mut s6 = s4.clone();
{ let key = (0_i64); let value = V::int((100_i64)); rt.list_store(&mut s4, key, value, At(0, 1103, 1118))?; }
{ let item = V::int((200_i64)); rt.list_push(&mut s4, item); }
let mut s7 = V::empty_map();
{ let key = (1_i64); let value = V::int((1_i64)); rt.int_map_store(&mut s7, key, value); }
let mut s8 = s7.clone();
{ let key = (1_i64); let value = V::int((2_i64)); rt.int_map_store(&mut s7, key, value); }
{ let key = (2_i64); let value = V::int((3_i64)); rt.int_map_store(&mut s7, key, value); }
let mut s9 = (0_i64);
{ let list = s4.clone(); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 1254, 1306))?; position += 1; let mut s10 = value.int(); { let key = (1_i64); let value = V::int(s10); rt.list_store(&mut s4, key, value, At(0, 1274, 1290))?; }
s9 = { let value = s10; rt.add(s9, value, At(0, 1291, 1304))? };
 } }
return Ok({ let f0 = s6; let f1 = s4; let f2 = s8; let f3 = s7; let f4 = V::int(s9); image.shape0.record([f1, f0, f3, f2, f4]) });
}

fn xsh_1_checked(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
if (s0 < (2_i64)) { return Err::<i64, Exit>({ let s2 = image.constants[0].clone(); { let s3 = s0; raise("Case", "Case", "Failed", vec![("message", s2), ("code", V::int(s3))]) } });
 }
return Ok::<i64, Exit>(s0);
}

fn xsh_2_case_kept_result(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let result = { let a0 = s0; let prior = rt.enter_call(1, At(0, 1654, 1664)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1654, 1664))) }.map(V::int); rt.settle(result)? };
let mut s4 = match { let a0 = (s1.len() as i64); let prior = rt.enter_call(1, At(0, 1679, 1703)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1679, 1703))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 1679, 1704))) };
if (s0 == (7_i64)) { return unwrap(s3).map(|value| value.borrow().int());
 }
return Ok::<i64, Exit>(s4);
}

fn xsh_3_case_result_items(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = V::empty_list();
{ let item = { let result = { let a0 = s0; let prior = rt.enter_call(1, At(0, 1834, 1844)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1834, 1844))) }.map(V::int); rt.settle(result)? }; rt.list_push(&mut s3, item); }
{ let item = { let result = { let a0 = (s1.len() as i64); let prior = rt.enter_call(1, At(0, 1858, 1882)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1858, 1882))) }.map(V::int); rt.settle(result)? }; rt.list_push(&mut s3, item); }
return Ok::<i64, Exit>(rt.add(s3.borrow().count(), match unwrap(rt.list_at(s3.borrow(), (0_i64), At(0, 1904, 1912))?.to_owned()).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (40_i64) } }, At(0, 1889, 1919))?);
}

fn xsh_4_case_result_choice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if (s1 == "") { { { let result = { let a0 = s0; let prior = rt.enter_call(1, At(0, 2015, 2025)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 2015, 2025))) }.map(V::int); rt.settle(result)? } } } else { { { let result = { let a0 = (3_i64); let prior = rt.enter_call(1, At(0, 2035, 2045)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 2035, 2045))) }.map(V::int); rt.settle(result)? } } });
return Ok::<i64, Exit>(rt.add(match unwrap(s3).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (100_i64) } }, (1_i64), At(0, 2053, 2072))?);
}

fn xsh_5_case_result_record(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let f0 = { let result = { let a0 = s0; let prior = rt.enter_call(1, At(0, 2140, 2150)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 2140, 2150))) }.map(V::int); rt.settle(result)? }; let f1 = V::int((s1.len() as i64)); image.shape1.record([f0, f1]) });
}

fn xsh_6_case_unsigned_let(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let value = rt.sub(s0, (2_i64), At(0, 2250, 2255))?; rt.unsigned(value, "value", "UInt", At(0, 2233, 2256))? };
return Ok(rt.add(s3, (s1.len() as i64), At(0, 2258, 2280))?);
}

fn xsh_7_case_unsigned_assign(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let value = (s1.len() as i64); rt.unsigned(value, "value", "UInt", At(0, 2340, 2373))? };
s3 = { let value = s0; rt.unsigned(value, "assignment", "UInt", At(0, 2375, 2384))? };
s3 = { let value = { let value = (1_i64); rt.sub(s3, value, At(0, 2386, 2396))? }; rt.unsigned(value, "assignment", "UInt", At(0, 2386, 2396))? };
return Ok(s3);
}

fn xsh_8_case_parts(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok(rt.add((rt.split(s1, "")).borrow().count(), rt.mul((rt.split(s1, ",")).borrow().count(), s0, At(0, 2475, 2500))?, At(0, 2452, 2500))?);
}

fn xsh_9_case_call_order(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(1, At(0, 2652, 2662)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 2652, 2662))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2652, 2663))) }; let right = match { let a0 = rt.sub((s1.len() as i64), (1_i64), At(0, 2674, 2693))?; let prior = rt.enter_call(1, At(0, 2666, 2694)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 2666, 2694))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2666, 2695))) }; rt.add(left, right, At(0, 2652, 2695))? });
}

fn xsh_10_case_written_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::list(vec![V::int(s0), V::int((2_i64))]);
{ let list = s3.clone(); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 2850, 2933))?; position += 1; let mut s4 = value.int(); { let item = V::int(rt.add(s4, (s1.len() as i64), At(0, 2887, 2910))?); rt.list_push(&mut s3, item); }
{ let key = (0_i64); let value = V::int((9_i64)); rt.list_store(&mut s3, key, value, At(0, 2916, 2930))?; }
 } }
return Ok(s3);
}

fn xsh_11_case_kept_items(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::list(vec![rt.split(s1, ","), V::list(vec![V::str(s1)])]);
return Ok({ let mut items = Vec::new(); { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 3049, 3064))?; position += 1; let mut s4 = value; { let list = s4; let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 3065, 3080))?; position += 1; let mut s5 = value; if ((s5.text().len() as i64) != s0) { let item = s5.to_owned(); items.push(item); } } } } } V::list(items) });
}

fn xsh_12_case_guard(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, ",");
let mut s4 = match s3.borrow().get(s0) { Some(value) => value.to_owned(), None => { return Ok(image.constants[1].clone());
 unreachable!("a guard body that ends") } };
return Ok(s4);
}

fn xsh_13_case_find(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok(match find(s1, "b") { None => { s0 }, Some(value) => { let s3 = value; { rt.mul({ let s4 = s3; s4 }, (2_i64), At(0, 3340, 3353))? } } });
}

fn xsh_14_case_edges(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if s1.starts_with("a") { { (1_i64) } } else { { (0_i64) } });
let mut s4 = (if s1.ends_with("b") { { (2_i64) } } else { { (0_i64) } });
return Ok(rt.add(rt.add(s3, s4, At(0, 3611, 3623))?, s0, At(0, 3611, 3627))?);
}

fn xsh_15_propagated(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(1, At(0, 3767, 3777)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 3767, 3777))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3767, 3778))) }; let right = (1_i64); rt.add(left, right, At(0, 3767, 3782))? });
}

fn xsh_16_returned(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
return { let a0 = rt.sub(s0, (1_i64), At(0, 3837, 3842))?; let prior = rt.enter_call(15, At(0, 3826, 3843)); let result = xsh_15_propagated(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 15, At(0, 3826, 3843))) };
}

fn xsh_17_held(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let mut s2 = { let result = { let a0 = s0; let prior = rt.enter_call(15, At(0, 3897, 3910)); let result = xsh_15_propagated(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 15, At(0, 3897, 3910))) }.map(V::int); rt.settle(result)? };
return unwrap(s2).map(|value| value.borrow().int());
}

fn xsh_18_stated(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<(), Exit> {
if (match { let a0 = s0; let prior = rt.enter_call(16, At(0, 3976, 3987)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 3976, 3987))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3976, 3988))) } < (0_i64)) { return Err::<(), Exit>(failure("negative"));
 }
return Ok(());
}

fn xsh_19_case_path_returned(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(16, At(0, 4061, 4072)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 4061, 4072))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4061, 4073))) }; let right = match { let a0 = (s1.len() as i64); let prior = rt.enter_call(16, At(0, 4076, 4101)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 4076, 4101))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4076, 4102))) }; rt.add(left, right, At(0, 4061, 4102))? });
}

fn xsh_20_case_path_kept(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(17, At(0, 4168, 4175)); let result = xsh_17_held(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 17, At(0, 4168, 4175))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4168, 4176))) }; let right = match { let a0 = (s1.len() as i64); let prior = rt.enter_call(17, At(0, 4179, 4200)); let result = xsh_17_held(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 17, At(0, 4179, 4200))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4179, 4201))) }; rt.add(left, right, At(0, 4168, 4201))? });
}

fn xsh_21_case_path_stated(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
match { let a0 = s0; let prior = rt.enter_call(18, At(0, 4274, 4283)); let result = xsh_18_stated(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 18, At(0, 4274, 4283))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4274, 4284))) };
match { let a0 = (s1.len() as i64); let prior = rt.enter_call(18, At(0, 4286, 4309)); let result = xsh_18_stated(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 18, At(0, 4286, 4309))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4286, 4310))) };
return Ok::<i64, Exit>(s0);
}

fn xsh_22_case_path_handled(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(16, At(0, 4469, 4480)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 4469, 4480))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; match { let a0 = s0; let prior = rt.enter_call(1, At(0, 4484, 4494)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 4484, 4494))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4484, 4495))) } } }; let right = (s1.len() as i64); rt.add(left, right, At(0, 4468, 4514))? });
}

fn xsh_23_case_path_unpropagated(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
if (s1 == "") { return { let a0 = s0; let prior = rt.enter_call(1, At(0, 4592, 4602)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 4592, 4602))) };
 }
return { let a0 = s0; let prior = rt.enter_call(16, At(0, 4621, 4632)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 4621, 4632))) };
}

fn xsh_24_case_spin(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (0_i64);
while ((s1 == "spin") || ((s3 < s0) && (s3 < (3_i64)))) { rt.poll_while(At(0, 4696, 4793))?; s3 = (if (s3 < (1000_i64)) { { rt.add(s3, (1_i64), At(0, 4770, 4778))? } } else { { (0_i64) } });
 }
return Ok(s3);
}

fn xsh_25_size_of(rt: &mut Runtime<'_>, image: &Image, s0: &str, s1: i64, s2: R<'_>) -> Result<V, Exit> {

if (s0 == "") { return Ok(image.constants[2].clone());
 }
if ((s0.len() as i64) < s1) { return Ok(image.constants[3].clone());
 } else { return Ok(s2.to_owned());
 }
unreachable!("a body without a value")
}

fn xsh_26_moved(rt: &mut Runtime<'_>, image: &Image, p0: V, s1: i64, s2: &str) -> Result<V, Exit> {
let s0 = p0.borrow();
let mut s4 = p0;
{ let value = { let value = s1; let old = image.shape2.field(s4.borrow(), 4, At(0, 5168, 5185))?.int(); V::int(rt.add(old, value, At(0, 5168, 5185))?) }; image.shape2.store(&mut s4, 4, value, At(0, 5168, 5185))?; }
{ let value = { let value = V::str(s2); V::concat(&[image.shape2.field(s4.borrow(), 0, At(0, 5187, 5204))?.text(), value.text()]) }; image.shape2.store(&mut s4, 0, value, At(0, 5187, 5204))?; }
{ let item = V::int(s1); image.shape2.push(&mut s4, 2, item, At(0, 5206, 5224))?; }
{ let value = V::str(s2); image.shape2.store(&mut s4, 1, value, At(0, 5226, 5242))?; }
return Ok(s4);
}

fn xsh_27_size_name(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
return Ok({ let subject = s0.to_owned(); if subject.borrow().is("Empty") { { image.constants[7].clone() } } else if subject.borrow().is("Short") { { image.constants[8].clone() } } else if subject.borrow().is("Long") { { image.constants[9].clone() } } else { unreachable!("a match that names every variant") } });
}

fn xsh_28_case_variants(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[5].borrow(); let prior = rt.enter_call(25, At(0, 5431, 5444)); let result = xsh_25_size_of(rt, image, a0, a1, a2); rt.leave_call(prior); result }?;
let mut s6 = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[10].borrow(); let prior = rt.enter_call(25, At(0, 5459, 5489)); let result = xsh_25_size_of(rt, image, a0, a1, a2); rt.leave_call(prior); result }?;
let mut s7 = (if same(s3.borrow(), s6.borrow()) { { image.constants[11].clone() } } else { { image.constants[12].clone() } });
let mut s8 = (if (s0 > (1_i64)) { { image.constants[13].clone() } } else { { image.constants[14].clone() } });
if (!same(s3.borrow(), s8.borrow()) && !s3.borrow().is("Short")) { return Ok(V::concat(&[({ let a0 = s3.borrow(); let prior = rt.enter_call(27, At(0, 5613, 5628)); let result = xsh_27_size_name(rt, image, a0); rt.leave_call(prior); result }?).borrow().text(), "!", s7.text()]));
 }
return Ok(V::concat(&[({ let a0 = s3.borrow(); let prior = rt.enter_call(27, At(0, 5683, 5698)); let result = xsh_27_size_name(rt, image, a0); rt.leave_call(prior); result }?).borrow().text(), s7.text(), ({ let a0 = { let a0 = s1; let a1 = s0; let a2 = image.constants[5].borrow(); let prior = rt.enter_call(25, At(0, 5718, 5734)); let result = xsh_25_size_of(rt, image, a0, a1, a2); rt.leave_call(prior); result }?; let prior = rt.enter_call(27, At(0, 5708, 5735)); let result = xsh_27_size_name(rt, image, a0.borrow()); rt.leave_call(prior); result }?).borrow().text()]));
}

fn xsh_29_case_record_stores(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[15].clone(); let f1 = V::int((1_i64)); let f2 = V::str(s1); let f3 = V::empty_list(); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
{ let value = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[5].borrow(); let prior = rt.enter_call(25, At(0, 5954, 5967)); let result = xsh_25_size_of(rt, image, a0, a1, a2); rt.leave_call(prior); result }?; image.shape2.store(&mut s4, 3, value, At(0, 5940, 5968))?; }
{ let value = { let value = s0; let old = image.shape2.field(s4.borrow(), 4, At(0, 5970, 5988))?.int(); V::int(rt.add(old, value, At(0, 5970, 5988))?) }; image.shape2.store(&mut s4, 4, value, At(0, 5970, 5988))?; }
{ let value = { let value = (1_i64); let old = image.shape2.field(s4.borrow(), 4, At(0, 5990, 6008))?.int(); V::int(rt.sub(old, value, At(0, 5990, 6008))?) }; image.shape2.store(&mut s4, 4, value, At(0, 5990, 6008))?; }
let mut s5 = { let a0 = s4.clone(); let a1 = s0; let a2 = "moved"; let prior = rt.enter_call(26, At(0, 6022, 6038)); let result = xsh_26_moved(rt, image, a0, a1, a2); rt.leave_call(prior); result }?;
{ let value = image.shape2.field(s5.borrow(), 2, At(0, 6055, 6065))?.to_owned(); image.shape2.store(&mut s4, 2, value, At(0, 6041, 6066))?; }
{ let item = V::int(s0); image.shape2.push(&mut s4, 2, item, At(0, 6068, 6087))?; }
return Ok(V::list(vec![s3, s4, s5.clone(), { let a0 = s5.clone(); let a1 = (1_i64); let a2 = "again"; let prior = rt.enter_call(26, At(0, 6112, 6141)); let result = xsh_26_moved(rt, image, a0, a1, a2); rt.leave_call(prior); result }?]));
}

fn xsh_30_wound(rt: &mut Runtime<'_>, image: &Image, p0: V, s1: i64) -> Result<V, Exit> {
let s0 = p0.borrow();
let k0 = image.shape2.field(s0, 4, At(0, 6247, 6258))?.int();
let k1 = image.shape2.field(s0, 0, At(0, 6260, 6270))?.to_owned();
let k2 = image.shape2.field(s0, 2, At(0, 6301, 6311))?.to_owned();
let mut s3 = p0;
{ let value = V::int(s1); image.shape2.store(&mut s3, 4, value, At(0, 6214, 6230))?; }
{ let value = { let mut text = String::new(); let part = V::int(k0); rt.show(&mut text, &part, At(0, 6247, 6258))?; text.push_str(k1.text()); let part = V::int(image.shape2.field(s3.borrow(), 4, At(0, 6272, 6282))?.int()); rt.show(&mut text, &part, At(0, 6272, 6282))?; V::string(text) }; image.shape2.store(&mut s3, 0, value, At(0, 6232, 6285))?; }
{ let item = V::int(k2.borrow().count()); image.shape2.push(&mut s3, 2, item, At(0, 6287, 6319))?; }
if ((k2.borrow().count() == 0) || k1.text().is_empty()) { { let value = V::null(); image.shape2.store(&mut s3, 1, value, At(0, 6373, 6389))?; }
 }
return Ok(s3);
}

fn xsh_31_case_record_handed(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[16].clone(); let f1 = V::int(s0); let f2 = V::str(s1); let f3 = V::list(vec![V::int(s0)]); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
s3 = { let a0 = s3; let a1 = (2_i64); let prior = rt.enter_call(30, At(0, 6619, 6634)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
s3 = { let a0 = s3.clone(); let a1 = image.shape2.field(s3.borrow(), 4, At(0, 6658, 6669))?.int(); let prior = rt.enter_call(30, At(0, 6645, 6670)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
let mut s5 = s3.clone();
for mut s6 in [(1_i64), (2_i64)] { rt.poll(At(0, 6694, 6756))?; s3 = { let a0 = { let a0 = s3; let a1 = s6; let a2 = "moved"; let prior = rt.enter_call(26, At(0, 6729, 6747)); let result = xsh_26_moved(rt, image, a0, a1, a2); rt.leave_call(prior); result }?; let a1 = s6; let prior = rt.enter_call(30, At(0, 6723, 6754)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
 }
return Ok(V::list(vec![s4.clone(), s5, s3, { let a0 = s4.clone(); let a1 = (9_i64); let prior = rt.enter_call(30, At(0, 6782, 6797)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?]));
}

fn xsh_32_case_bytes(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s5 = V::list(vec![match byte_at(s1, s0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 6886, 6888))?), Some(value) => { let s3 = value; V::int(s3) } }, match byte_at(s1, rt.sub((0_i64), (1_i64), At(0, 6903, 6905))?) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 6910, 6912))?), Some(value) => { let s4 = value; V::int(s4) } }]);
if (match byte_at(s1, s0) { Some(value) => value, None => (-1_i64) } == (98_i64)) { { let item = V::int((1_i64)); rt.list_push(&mut s5, item); }
 }
if (match byte_at(s1, rt.add(s0, (1_i64), At(0, 6976, 6981))?) { Some(value) => value, None => (-1_i64) } != (44_i64)) { { let item = V::int((2_i64)); rt.list_push(&mut s5, item); }
 }
if ((match byte_at(s1, (0_i64)) { Some(value) => value, None => (-1_i64) } >= (97_i64)) && (match byte_at(s1, (0_i64)) { Some(value) => value, None => (-1_i64) } <= (98_i64))) { { let item = V::int((3_i64)); rt.list_push(&mut s5, item); }
 }
let mut s7 = rt.byte_slice(s1, (0_i64), (1_i64), At(0, 7079, 7100))?;
{ let value = V::list(vec![match ord(s7.text()) { None => V::int((0_i64)), Some(value) => { let s8 = value; V::int(s8) } }, match ord(s1) { None => V::int((0_i64)), Some(value) => { let s9 = value; V::int(s9) } }]); rt.list_extend(&mut s5, &value); }
return Ok(s5);
}

fn xsh_33_case_byte_overflow(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok(match byte_at(s1, rt.add(s0, (9223372036854775807_i64), At(0, 7225, 7248))?) { None => s0, Some(value) => { let s3 = value; s3 } });
}

fn xsh_34_case_division(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = rt.sub(rt.sub((0_i64), (9223372036854775807_i64), At(0, 7317, 7337))?, (1_i64), At(0, 7317, 7341))?;
if (s1 == "") { return Ok(rt.div(s3, rt.sub(s0, (1_i64), At(0, 7358, 7363))?, At(0, 7351, 7364))?);
 }
if (s1 == "ab") { return Ok(rt.rem(s3, s0, At(0, 7390, 7397))?);
 }
return Ok(rt.sub(rt.div(rt.add(rt.mul(s0, (7_i64), At(0, 7419, 7424))?, (3_i64), At(0, 7419, 7428))?, (2_i64), At(0, 7418, 7433))?, rt.rem(s0, rt.sub((s1.len() as i64), (8_i64), At(0, 7441, 7460))?, At(0, 7436, 7461))?, At(0, 7418, 7461))?);
}

fn xsh_35_case_regex(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<bool, Exit> {
let mut s3 = { let text = V::str(s1); rt.matches(image.constants[17].borrow(), text.text(), At(0, 7522, 7549))? };
return Ok((s3 || ((s0 > (1_i64)) && { let text = V::concat(&[s1, (rt.byte_slice("é", (0_i64), (0_i64), At(0, 7593, 7614))?).borrow().text()]); rt.matches(image.constants[18].borrow(), text.text(), At(0, 7570, 7615))? })));
}

fn xsh_36_case_numbers(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = match parse_int(({ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 7689, 7690))?; V::string(text) }).borrow().text()) { Some(value) => value, None => { return Ok(rt.sub((0_i64), (5_i64), At(0, 7719, 7721))?);
 unreachable!("a guard body that ends") } };
let mut s4 = match parse_int(s1) { Some(value) => value, None => { return Ok(s3);
 unreachable!("a guard body that ends") } };
return Ok(rt.add(s3, s4, At(0, 7785, 7798))?);
}

fn xsh_37_lookup(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
if (s0 == (0_i64)) { return Ok(V::null());
 }
if ((s0 == (1_i64)) && (s1 == "")) { return Ok(V::null());
 }
return Ok(match image.constants[19].borrow().text_entry(s1) { Some(value) => value.to_owned(), None => V::str(s1) });
}

fn xsh_38_case_optional_binding(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = image.constants[1].clone();
match present({ let a0 = s0; let a1 = s1; let prior = rt.enter_call(37, At(0, 8033, 8048)); let result = xsh_37_lookup(rt, image, a0, a1); rt.leave_call(prior); result }?) { Some(value) => { let mut s4 = value; s3 = V::concat(&[s4.text(), "."]);
 }, None => { if (s0 == (0_i64)) { s3 = { let value = image.constants[20].clone(); V::concat(&[s3.text(), value.text()]) };
 } else { s3 = { let value = V::str(s1); V::concat(&[s3.text(), value.text()]) };
 }
 } }
return Ok(s3);
}

fn xsh_39_case_from_end(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, ",");
let mut s4 = rt.from_end(s3.borrow(), 1, At(0, 8254, 8263))?.to_owned();
if (s0 < (2_i64)) { return Ok(s4);
 }
return Ok(V::concat(&[s4.text(), rt.from_end(s3.borrow(), 3, At(0, 8298, 8307))?.text()]));
}

fn xsh_40_case_decode(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let text = V::concat(&["\"", s1, (if (s0 == (2_i64)) { "" } else { "\"" })]); rt.decode(text.text(), At(0, 8376, 8435)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Ok(image.constants[21].clone());
 unreachable!("a guard body that ends") } } };
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.checks[0], At(0, 8485, 8503)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Ok(image.constants[22].clone());
 unreachable!("a guard body that ends") } } };
return Ok(s4);
}

fn xsh_41_case_decode_error(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let text = (if (s0 > (2_i64)) { { V::str(s1) } } else { { { let mut text = String::new(); text.push_str("["); let part = V::int(s0); rt.show(&mut text, &part, At(0, 8660, 8661))?; text.push_str("]"); V::string(text) } } }); rt.decode(text.text(), At(0, 8619, 8667)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 8619, 8668))) };
return Ok::<V, Exit>(match { let value = s3; rt.require(value, &image.checks[1], At(0, 8674, 8689)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 8674, 8690))) });
}

fn xsh_42_case_ranges(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s4 = { let mut items = Vec::new(); { let start = (1_i64); let end = rt.add(s0, (1_i64), At(0, 8786, 8791))?; let range = rt.range(start, end, At(0, 8777, 8792))?; for value in range { rt.poll(At(0, 8765, 8792))?; let mut s3 = value; let item = V::int(s3); items.push(item); } } V::list(items) };
{ let start = s0; let end = rt.sub(s0, (3_i64), At(0, 8817, 8822))?; let range = rt.range(start, end, At(0, 8808, 8823))?; for value in range { rt.poll(At(0, 8796, 8847))?; let mut s5 = value; { let item = V::int(rt.mul(s5, (10_i64), At(0, 8835, 8844))?); rt.list_push(&mut s4, item); }
 } }
{ let start = s0; let end = s0; let range = rt.range(start, end, At(0, 8863, 8874))?; for value in range { rt.poll(At(0, 8850, 8894))?; let mut s6 = value; { let item = V::int(s6); rt.list_push(&mut s4, item); }
 } }
{ let start = (0_i64); let end = count_chars(s1); let range = rt.range(start, end, At(0, 8909, 8937))?; for value in range { rt.poll(At(0, 8897, 9020))?; let mut s7 = value; if (s7 == (1_i64)) { continue;
 }
if (s7 > (3_i64)) { break;
 }
{ let item = V::int(rt.add(s7, (100_i64), At(0, 9005, 9015))?); rt.list_push(&mut s4, item); }
 } }
return Ok(s4);
}

fn xsh_43_case_range_ends(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (0_i64);
{ let start = rt.sub((9223372036854775807_i64), s0, At(0, 9116, 9139))?; let end = (9223372036854775807_i64); let range = rt.range(start, end, At(0, 9110, 9161))?; for value in range { rt.poll(At(0, 9098, 9201))?; let mut s4 = value; s3 = { let value = rt.sub(s4, (9223372036854775800_i64), At(0, 9173, 9199))?; rt.add(s3, value, At(0, 9164, 9199))? };
 } }
{ let start = rt.add(s3, (s1.len() as i64), At(0, 9222, 9245))?; let end = rt.sub(s3, (90_i64), At(0, 9247, 9257))?; let range = rt.range(start, end, At(0, 9216, 9258))?; for value in range { rt.poll(At(0, 9204, 9298))?; let mut s5 = value; if (s5 < s3) { break;
 }
s3 = { let value = (1_i64); rt.add(s3, value, At(0, 9286, 9296))? };
 } }
{ let start = rt.sub((0_i64), (9223372036854775807_i64), At(0, 9319, 9339))?; let end = (if (s0 > (3_i64)) { { (9223372036854775807_i64) } } else { { rt.sub((0_i64), (9223372036854775807_i64), At(0, 9381, 9404))? } }); let range = rt.range(start, end, At(0, 9313, 9407))?; for value in range { rt.poll(At(0, 9301, 9425))?; let mut s6 = value; s3 = { let value = s6; rt.add(s3, value, At(0, 9410, 9423))? };
 } }
return Ok(s3);
}

fn xsh_44_case_map_index(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = V::empty_map();
let mut s4 = V::empty_map();
{ let list = rt.split(s1, ","); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 9559, 9644))?; position += 1; let mut s5 = value; { let key = (s5.text().len() as i64); let value = V::int(s0); rt.int_map_store(&mut s3, key, value); }
{ let key = s0; let value = V::list(vec![s5.to_owned(), V::str(s1)]); rt.int_map_store(&mut s4, key, value); }
 } }
let mut s6 = rt.int_at(s4.borrow(), s0, At(0, 9657, 9666))?.to_owned();
return Ok(rt.add(rt.add(rt.add(rt.int_at(s3.borrow(), (1_i64), At(0, 9669, 9678))?.int(), s6.borrow().count(), At(0, 9669, 9690))?, count_chars(rt.list_at(rt.int_at(s4.borrow(), s0, At(0, 9693, 9702))?, (1_i64), At(0, 9693, 9705))?.text()), At(0, 9669, 9719))?, (if (s0 > (3_i64)) { { rt.int_at(s3.borrow(), s0, At(0, 9734, 9743))?.int() } } else { { (0_i64) } }), At(0, 9669, 9757))?);
}

fn xsh_45_case_join(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, ",");
let mut s5 = { let mut items = Vec::new(); { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 9853, 9870))?; position += 1; let mut s4 = value; if ((s4.text().len() as i64) > (40_i64)) { let item = s4.to_owned(); items.push(item); } } } V::list(items) };
return Ok(V::concat(&[(rt.join(s3.borrow(), image.constants[23].borrow(), At(0, 9898, 9913))?).borrow().text(), (rt.join(s3.borrow(), image.constants[24].borrow(), At(0, 9916, 9930))?).borrow().text(), (rt.join(s5.borrow(), (V::str(s1)).borrow(), At(0, 9933, 9948))?).borrow().text(), (rt.join((V::list(vec![{ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 9955, 9956))?; V::string(text) }, V::str(s1)])).borrow(), (V::str(s1)).borrow(), At(0, 9951, 9976))?).borrow().text()]));
}

fn xsh_46_case_constant_records(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[24].clone(); let f1 = V::empty_list(); let f2 = V::null(); image.shape3.record([f1, f2, f0]) };
let mut s4 = image.constants[25].clone();
{ let value = V::int(s0); image.shape3.store(&mut s4, 1, value, At(0, 10097, 10110))?; }
{ let item = V::int(s0); image.shape3.push(&mut s4, 0, item, At(0, 10112, 10126))?; }
let mut s5 = V::list(vec![image.constants[26].clone(), s4.clone(), s3.clone()]);
if text_in("a", s1) { { let item = image.constants[27].clone(); rt.list_push(&mut s5, item); }
 }
return Ok(s5);
}

fn xsh_49_case_record_field_order(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let f0 = V::int(rt.add(s0, (1_i64), At(0, 11078, 11083))?); let f1 = V::int(rt.add(rt.add(s0, (s1.len() as i64), At(0, 11091, 11110))?, (2_i64), At(0, 11091, 11114))?); image.shape4.record([f1, f0]) });
}

fn xsh_50_record_list_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
if (s0 < (0_i64)) { return Err::<V, Exit>(failure("negative item"));
 }
return Ok::<V, Exit>({ let f0 = V::str(s1); let f1 = V::bool((s0 == (0_i64))); let f2 = V::int(rt.add(s0, (1_i64), At(0, 11327, 11332))?); let f3 = V::int(rt.add(s0, (2_i64), At(0, 11340, 11345))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_51_case_record_direct_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok::<V, Exit>({ let mut items = Vec::new(); { let list = V::list(vec![V::int(s0), V::int((0_i64))]); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 11464, 11479))?; position += 1; let mut s3 = value.int(); let item = match { let a0 = s3; let a1 = s1; let prior = rt.enter_call(50, At(0, 11437, 11462)); let result = xsh_50_record_list_item(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 50, At(0, 11437, 11462))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11437, 11463))) }; items.push(item); } } V::list(items) });
}

fn xsh_52_record_mixed_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
if (s0 < (0_i64)) { return Err::<V, Exit>(failure("negative item"));
 }
return Ok::<V, Exit>({ let f0 = V::str(s1); let f1 = V::bool((s0 == (0_i64))); let f2 = V::int(rt.add(s0, (1_i64), At(0, 11626, 11631))?); let f3 = V::int(rt.add(s0, (2_i64), At(0, 11639, 11644))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_53_case_record_mixed_consumer(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let a0 = s0; let a1 = s1; let prior = rt.enter_call(52, At(0, 11809, 11835)); let result = xsh_52_record_mixed_item(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 52, At(0, 11809, 11835))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11809, 11836))) };
let mut s5 = { let mut items = Vec::new(); { let list = V::list(vec![V::int((0_i64)), V::int(s0)]); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 11879, 11894))?; position += 1; let mut s4 = value.int(); let item = match { let a0 = s4; let a1 = s1; let prior = rt.enter_call(52, At(0, 11851, 11877)); let result = xsh_52_record_mixed_item(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 52, At(0, 11851, 11877))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11851, 11878))) }; items.push(item); } } V::list(items) };
return Ok::<V, Exit>({ let f0 = V::int(image.shape5.field(s3.borrow(), 1, At(0, 11909, 11919))?.int()); let f1 = s5; image.shape6.record([f0, f1]) });
}

fn xsh_54_record_narrow(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
return Ok(s0.to_owned());
}

fn xsh_55_case_record_width(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = V::int(s0); let f1 = V::str(s1); image.shape7.record([f1, f0]) };
return Ok({ let a0 = s3.borrow(); let prior = rt.enter_call(54, At(0, 12130, 12150)); let result = xsh_54_record_narrow(rt, image, a0); rt.leave_call(prior); result }?);
}

fn xsh_56_long_list_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64, s2: &str) -> Result<V, Exit> {
if (s0 == rt.sub(s1, (1_i64), At(0, 12441, 12447))?) { return Err::<V, Exit>({ let s4 = image.constants[28].clone(); { let s5 = s1; raise("Case", "Case", "Failed", vec![("message", s4), ("code", V::int(s5))]) } });
 }
return Ok::<V, Exit>({ let f0 = V::str(s2); let f1 = V::bool((s1 == (0_i64))); let f2 = V::int(s1); let f3 = V::int(rt.add(s1, (1_i64), At(0, 12498, 12504))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_57_case_long_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(5); let item = match { let a0 = s0; let a1 = (0_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12587, 12613)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12587, 12613))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12587, 12614))) }; items.push(item); let item = match { let a0 = s0; let a1 = (1_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12616, 12642)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12616, 12642))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12616, 12643))) }; items.push(item); let item = match { let a0 = s0; let a1 = (2_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12645, 12671)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12645, 12671))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12645, 12672))) }; items.push(item); let item = match { let a0 = s0; let a1 = (3_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12680, 12706)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12680, 12706))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12680, 12707))) }; items.push(item); let item = match { let a0 = s0; let a1 = (4_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12709, 12735)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12709, 12735))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12709, 12736))) }; items.push(item); V::list(items) });
}

fn xsh_58_case_long_nested(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let mut items = Vec::with_capacity(5); let item = { let mut items = Vec::with_capacity(5); let item = V::int(s0); items.push(item); let item = V::int((0_i64)); items.push(item); let item = V::int((1_i64)); items.push(item); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((1_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); let item = V::int((4_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((4_i64)); items.push(item); let item = V::int((5_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((3_i64)); items.push(item); let item = V::int((4_i64)); items.push(item); let item = V::int((5_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((6_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::new(); { let start = (0_i64); let end = rt.rem((s1.len() as i64), (6_i64), At(0, 13034, 13053))?; let range = rt.range(start, end, At(0, 13025, 13054))?; for value in range { rt.poll(At(0, 13016, 13054))?; let mut s3 = value; let item = V::int(s3); items.push(item); } } V::list(items) }; items.push(item); V::list(items) });
}

fn xsh_59_case_long_record_snapshots(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[29].clone(); let f1 = V::int(s0); let f2 = V::str(s1); let f3 = V::list(vec![V::int(s0)]); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
s3 = { let a0 = s3; let a1 = (2_i64); let prior = rt.enter_call(30, At(0, 13203, 13218)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
let mut s5 = s3.clone();
s3 = { let a0 = s3; let a1 = (3_i64); let prior = rt.enter_call(30, At(0, 13250, 13265)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
return Ok({ let mut items = Vec::with_capacity(6); let item = s4.clone(); items.push(item); let item = s5.clone(); items.push(item); let item = s3.clone(); items.push(item); let item = { let a0 = s4.clone(); let a1 = (9_i64); let prior = rt.enter_call(30, At(0, 13292, 13308)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = { let a0 = s5.clone(); let a1 = (10_i64); let prior = rt.enter_call(30, At(0, 13310, 13327)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = { let a0 = s3.clone(); let a1 = (11_i64); let prior = rt.enter_call(30, At(0, 13329, 13345)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); V::list(items) });
}

fn xsh_60_case_list_shapes(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::empty_list();
let mut s4 = V::list(vec![V::int(s0), V::int((s1.len() as i64)), V::int((0_i64)), V::int((1_i64))]);
let mut s5 = image.constants[30].clone();
return Ok(V::list(vec![s3, s4, s5]));
}

fn xsh_61_long_word(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 13662, 13663))?; text.push_str(s1); V::string(text) });
}

fn xsh_62_case_long_checks_defaults(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let text = (if (s0 > (2_i64)) { { V::str(s1) } } else { { image.constants[33].clone() } }); rt.decode(text.text(), At(0, 13901, 13951)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 13901, 13952))) };
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.checks[2], At(0, 13969, 13987)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 13969, 13988))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(6); let item = { let a0 = (2_i64); let a1 = "default"; let prior = rt.enter_call(61, At(0, 13995, 14006)); let result = xsh_61_long_word(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = { let a0 = s0; let a1 = "default"; let prior = rt.enter_call(61, At(0, 14008, 14020)); let result = xsh_61_long_word(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = { let a0 = s0; let a1 = s1; let prior = rt.enter_call(61, At(0, 14022, 14047)); let result = xsh_61_long_word(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = match image.constants[34].borrow().text_entry("a") { Some(value) => value.to_owned(), None => image.constants[24].clone() }; items.push(item); let item = s4; items.push(item); let item = V::str(s1); items.push(item); V::list(items) });
}

fn xsh_63_case_word_ops(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = rt.sub(rt.mul(s0, (9_i64), At(0, 14150, 14155))?, (4_i64), At(0, 14150, 14159))?;
let mut s4 = rt.add((s1.len() as i64), (7_i64), At(0, 14173, 14192))?;
let mut s5 = rt.word_sar((((s3 & s4) | rt.add(s0, (1_i64), At(0, 14235, 14240))?) ^ rt.word_shr(s3, (1_i64), At(0, 14251, 14267))?), (2_i64), At(0, 14207, 14280))?;
return Ok(rt.add(rt.word_shr(rt.word_shl(s5, (3_i64), At(0, 14283, 14300))?, (1_i64), At(0, 14283, 14312))?, (rt.word_sar(rt.sub(s0, (3_i64), At(0, 14316, 14321))?, (4_i64), At(0, 14315, 14334))? & rt.sub((0_i64), (1_i64), At(0, 14344, 14346))?), At(0, 14283, 14347))?);
}

fn xsh_64_case_word_shift_count(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if (s1 == "") { { s0 } } else { { (2_i64) } });
return Ok((rt.word_shl(rt.mul(s0, (3_i64), At(0, 14454, 14459))?, s3, At(0, 14453, 14476))? ^ rt.word_shr(rt.add(s0, (1_i64), At(0, 14487, 14492))?, s3, At(0, 14486, 14509))?));
}

fn xsh_65_case_bytes_reads(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = (s1.len() as i64);
let mut s7 = V::list(vec![V::int(image.constants[35].borrow().count()), match rt.byte_at(image.constants[35].borrow(), s0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 14661, 14663))?), Some(value) => { let s4 = value; V::int(s4) } }, match rt.byte_at(image.constants[35].borrow(), rt.sub((0_i64), (1_i64), At(0, 14686, 14688))?) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 14693, 14695))?), Some(value) => { let s5 = value; V::int(s5) } }, match rt.byte_at(image.constants[35].borrow(), (40_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 14725, 14727))?), Some(value) => { let s6 = value; V::int(s6) } }]);
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), s0) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 14778, 14780))?), Some(value) => { let s8 = value; V::int(s8) } }, match rt.bytes_read_be(image.constants[35].borrow(), (4_i64), s0) { None => V::int(rt.sub((0_i64), (5_i64), At(0, 14819, 14821))?), Some(value) => { let s9 = value; V::int(s9) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (8_i64), (1_i64)) { None => V::int(rt.sub((0_i64), (6_i64), At(0, 14872, 14874))?), Some(value) => { let s10 = value; V::int(s10) } }, match rt.bytes_read_be(image.constants[35].borrow(), (8_i64), (1_i64)) { None => V::int(rt.sub((0_i64), (7_i64), At(0, 14913, 14915))?), Some(value) => { let s11 = value; V::int(s11) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (2_i64), (2_i64)) { None => V::int(rt.sub((0_i64), (8_i64), At(0, 14966, 14968))?), Some(value) => { let s12 = value; V::int(s12) } }, match rt.bytes_read_le(image.constants[35].borrow(), (3_i64), (2_i64)) { None => V::int(rt.sub((0_i64), (9_i64), At(0, 15007, 15009))?), Some(value) => { let s13 = value; V::int(s13) } }, match rt.bytes_read_le(image.constants[35].borrow(), (1_i64), (40_i64)) { None => V::int(rt.sub((0_i64), (10_i64), At(0, 15049, 15052))?), Some(value) => { let s14 = value; V::int(s14) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), rt.add(s0, s3, At(0, 15097, 15105))?) { None => V::int(rt.sub((0_i64), (11_i64), At(0, 15110, 15113))?), Some(value) => { let s15 = value; V::int(s15) } }, match rt.bytes_read_be(image.constants[35].borrow(), (2_i64), s3) { None => V::int(rt.sub((0_i64), (12_i64), At(0, 15155, 15158))?), Some(value) => { let s16 = value; V::int(s16) } }]); rt.list_extend(&mut s7, &value); }
if (match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), (0_i64)) { None => (0_i64), Some(value) => { let s17 = value; s17 } } > (0_i64)) { { let item = V::int((1_i64)); rt.list_push(&mut s7, item); }
 }
if (rt.byte_at(image.constants[35].borrow(), (1_i64)) == Some((98_i64))) { { let item = V::int((2_i64)); rt.list_push(&mut s7, item); }
 }
if (image.constants[35].borrow().count() == 0) { { let item = V::int((3_i64)); rt.list_push(&mut s7, item); }
 }
return Ok(s7);
}

fn xsh_66_case_bytes_sum(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if (s0 < (0_i64)) { { (0_i64) } } else if (s0 > image.constants[35].borrow().count()) { { image.constants[35].borrow().count() } } else { { s0 } });
let mut s4 = (s1.len() as i64);
let mut s5 = (0_i64);
{ let bytes = image.constants[35].borrow(); for byte in bytes.bytes() { rt.poll(At(0, 15526, 15624))?; let mut s6 = *byte as i64; if (s5 < s3) { s4 = { let value = rt.mul(s6, rt.add(s5, (1_i64), At(0, 15593, 15602))?, At(0, 15585, 15603))?; rt.add(s4, value, At(0, 15576, 15603))? };
 }
s5 = { let value = (1_i64); rt.add(s5, value, At(0, 15610, 15621))? };
 } }
return Ok(rt.add(s4, s5, At(0, 15627, 15640))?);
}

fn xsh_67_case_bytes_slice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.byte_slice_to_end(s1, (if (s1 == "") { { (0_i64) } } else { { (1_i64) } }), At(0, 15713, 15760))?;
let mut s4 = rt.byte_slice_to_end(s1, (s1.len() as i64), At(0, 15774, 15806))?;
let mut s5 = (if (s0 < (0_i64)) { { (0_i64) } } else { { s0 } });
let mut s6 = rt.bytes_slice(image.constants[35].borrow(), s5, Some((4_i64)), At(0, 15867, 15901))?;
let mut s7 = rt.bytes_slice(image.constants[35].borrow(), s5, Option::<i64>::None, At(0, 15919, 15950))?;
let mut s8 = (if (s0 < (0_i64)) { { (1_i64) } } else { { s0 } });
let mut s9 = rt.bytes_slice(image.constants[35].borrow(), s8, Some((2_i64)), At(0, 16005, 16033))?;
let mut s10 = rt.bytes_slice(s6.borrow(), (1_i64), Some((2_i64)), At(0, 16048, 16065))?;
return Ok({ let mut items = Vec::with_capacity(8); let item = V::int((s3.text().len() as i64)); items.push(item); let item = V::int((s4.text().len() as i64)); items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = V::int(s7.borrow().count()); items.push(item); let item = V::int(s9.borrow().count()); items.push(item); let item = V::int(s10.borrow().count()); items.push(item); let item = match rt.byte_at(s6.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 16178, 16180))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s10.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 16202, 16204))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); V::list(items) });
}

fn xsh_68_case_bytes_pack(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = (if (s1 == "") { { image.constants[36].clone() } } else { { image.constants[37].clone() } });
let mut s4 = match rt.bytes_pack_le(s0, (8_i64), At(0, 16341, 16360)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16341, 16361))) };
let mut s5 = match rt.bytes_pack_be(s0, (4_i64), At(0, 16374, 16393)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16374, 16394))) };
let mut s6 = match { let endian = s3.clone(); rt.bytes_pack_signed(s0, (8_i64), endian.text(), At(0, 16410, 16440)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16410, 16441))) };
let mut s7 = match { let endian = image.constants[37].clone(); rt.bytes_pack_signed(s0, (4_i64), endian.text(), At(0, 16461, 16491)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16461, 16492))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(10); let item = V::int(s4.borrow().count()); items.push(item); let item = V::int(s5.borrow().count()); items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = V::int(s7.borrow().count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 16573, 16575))?), Some(value) => { let s8 = value; V::int(s8) } }; items.push(item); let item = match rt.byte_at(s5.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 16595, 16597))?), Some(value) => { let s9 = value; V::int(s9) } }; items.push(item); let item = match rt.byte_at(s4.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 16624, 16626))?), Some(value) => { let s10 = value; V::int(s10) } }; items.push(item); let item = match rt.byte_at(s6.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 16649, 16651))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s7.borrow(), (3_i64)) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 16678, 16680))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); let item = match rt.bytes_read_le(s4.borrow(), (8_i64), (0_i64)) { None => V::int(rt.sub((0_i64), (5_i64), At(0, 16711, 16713))?), Some(value) => { let s13 = value; V::int(s13) } }; items.push(item); V::list(items) });
}

fn xsh_69_case_bytes_pack_errors(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match rt.bytes_pack_le(s0, (3_i64), At(0, 16797, 16816)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[38].clone() } };
let mut s4 = match rt.bytes_pack_be(s0, (4_i64), At(0, 16843, 16862)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[39].clone() } };
let mut s5 = (if (s1 == "") { { image.constants[40].clone() } } else { { V::str(s1) } });
let mut s6 = match { let endian = s5.clone(); rt.bytes_pack_signed(s0, (4_i64), endian.text(), At(0, 16948, 16978)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[41].clone() } };
return Ok({ let mut items = Vec::with_capacity(6); let item = V::int(s3.borrow().count()); items.push(item); let item = V::int(s4.borrow().count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 17042, 17044))?), Some(value) => { let s7 = value; V::int(s7) } }; items.push(item); let item = match rt.byte_at(s4.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 17067, 17069))?), Some(value) => { let s8 = value; V::int(s8) } }; items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = match rt.byte_at(s6.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 17106, 17108))?), Some(value) => { let s9 = value; V::int(s9) } }; items.push(item); V::list(items) });
}

fn xsh_70_error_make(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok(error_value("Case", "Case", "Failed", vec![("message", V::str(s1)), ("code", V::int(s0))]));
}

fn xsh_71_case_error_raised(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Err::<i64, Exit>({ let error = { let a0 = rt.add(s0, (1_i64), At(0, 17271, 17276))?; let a1 = s1; let prior = rt.enter_call(70, At(0, 17260, 17283)); let result = xsh_70_error_make(rt, image, a0, a1); rt.leave_call(prior); result }?; raise_value(error) });
}

fn xsh_72_case_error_branch(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
if (s0 < (0_i64)) { return Err::<i64, Exit>({ let s3 = V::str(s1); { let s4 = s0; raise("Case", "Case", "Failed", vec![("message", s3), ("code", V::int(s4))]) } });
 } else { return Ok::<i64, Exit>(rt.mul(s0, (2_i64), At(0, 17413, 17418))?);
 }
unreachable!("a body without a value")
}

fn xsh_73_case_error_fallback(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = match { let a0 = s0; let a1 = s1; let prior = rt.enter_call(71, At(0, 17492, 17518)); let result = xsh_71_case_error_raised(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 71, At(0, 17492, 17518))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; rt.sub((0_i64), (7_i64), At(0, 17522, 17524))? } };
let mut s4 = match { let a0 = s0; let a1 = s1; let prior = rt.enter_call(72, At(0, 17540, 17566)); let result = xsh_72_case_error_branch(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 72, At(0, 17540, 17566))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; rt.sub((0_i64), (9_i64), At(0, 17570, 17572))? } };
return Ok(rt.add(s3, s4, At(0, 17575, 17589))?);
}

fn xsh_74_case_discard_comp(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let mut items = Vec::new(); { let start = (0_i64); let end = (6_i64); let range = rt.range(start, end, At(0, 17682, 17690))?; for _ in range { rt.poll(At(0, 17673, 17690))?; let item = V::int(s0); items.push(item); } } V::list(items) };
let mut s4 = { let mut items = Vec::new(); { let bytes = image.constants[35].borrow(); for _ in bytes.bytes() { rt.poll(At(0, 17727, 17748))?; let item = V::int((s1.len() as i64)); items.push(item); } } V::list(items) };
let mut s6 = { let mut items = Vec::new(); { let start = (0_i64); let end = (10_i64); let range = rt.range(start, end, At(0, 17787, 17796))?; for value in range { rt.poll(At(0, 17774, 17796))?; let mut s5 = value; if (rt.rem(s5, (2_i64), At(0, 17800, 17809))? == (1_i64)) { let item = V::int(s5); items.push(item); } } } V::list(items) };
let mut s8 = { let mut items = Vec::new(); { let list = image.constants[42].borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 17837, 17859))?; position += 1; let mut s7 = value.int(); let item = V::int(s7); items.push(item); } } V::list(items) };
return Ok(V::list(vec![s3, s4, s6, s8]));
}

fn xsh_75_case_bytes_module(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::bytes(s1.as_bytes());
let mut s4 = rt.bytes_concat((V::list(vec![s3.clone(), image.constants[43].clone(), V::bytes("xy".as_bytes())])).borrow(), At(0, 18022, 18076))?;
let mut s5 = match rt.bytes_zero(rt.add(s0, (2_i64), At(0, 18102, 18107))?, At(0, 18091, 18108)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 18091, 18109))) };
let mut s6 = match rt.bytes_from_ints((V::list(vec![V::int((65_i64)), V::int((66_i64)), V::int(s0), V::int((255_i64))])).borrow(), At(0, 18123, 18156)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 18123, 18157))) };
let mut s8 = match rt.bytes_with(s4.borrow(), (1_i64), image.constants[44].borrow(), At(0, 18174, 18208)) { None => image.constants[38].clone(), Some(value) => { let s7 = value; s7.clone() } };
let mut s10 = match rt.bytes_with(s4.borrow(), (100_i64), image.constants[44].borrow(), At(0, 18235, 18271)) { None => image.constants[45].clone(), Some(value) => { let s9 = value; s9.clone() } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(10); let item = V::int(s3.borrow().count()); items.push(item); let item = V::int(s4.borrow().count()); items.push(item); let item = V::int(s5.borrow().count()); items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = V::int(s8.borrow().count()); items.push(item); let item = V::int(s10.borrow().count()); items.push(item); let item = match rt.byte_at(s8.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 18402, 18404))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s8.borrow(), (1_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 18428, 18430))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); let item = match rt.byte_at(s8.borrow(), (2_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 18454, 18456))?), Some(value) => { let s13 = value; V::int(s13) } }; items.push(item); let item = match rt.byte_at(s6.borrow(), (2_i64)) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 18477, 18479))?), Some(value) => { let s14 = value; V::int(s14) } }; items.push(item); V::list(items) });
}

fn xsh_76_case_bytes_module_errors(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match rt.bytes_zero(rt.sub(s0, (s1.len() as i64), At(0, 18582, 18601))?, At(0, 18571, 18602)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[46].clone() } };
let mut s4 = match rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((256_i64))])).borrow(), At(0, 18627, 18652)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[47].clone() } };
let mut s5 = match rt.bytes_from_ints((V::list(vec![V::int(s0), V::int(rt.sub((0_i64), (1_i64), At(0, 18702, 18704))?)])).borrow(), At(0, 18682, 18706)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[48].clone() } };
let mut s6 = rt.bytes_concat((V::empty_list()).borrow(), At(0, 18736, 18752))?;
return Ok(V::list(vec![V::int(s3.borrow().count()), V::int(s4.borrow().count()), V::int(s5.borrow().count()), V::int(s6.borrow().count())]));
}

fn xsh_77_case_record_spread(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[49].clone(); let f1 = V::int((1_i64)); let f2 = V::str(s1); let f3 = V::empty_list(); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = { let base = s3.clone(); let f0 = V::int(s0); let f1 = V::list(vec![V::int(s0)]); image.shape2.record([image.shape2.field(base.borrow(), 0, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 1, At(0, 0, 0))?.to_owned(), f1, image.shape2.field(base.borrow(), 3, At(0, 0, 0))?.to_owned(), f0]) };
let mut s5 = { let base = s4.clone(); let f0 = V::concat(&[s1, "!"]); image.shape2.record([f0, image.shape2.field(base.borrow(), 1, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 2, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 3, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 4, At(0, 0, 0))?.to_owned()]) };
let mut s6 = { let base = s3.clone(); let f0 = V::int((7_i64)); let f1 = V::int(rt.add(s0, (2_i64), At(0, 19072, 19077))?); image.shape2.record([image.shape2.field(base.borrow(), 0, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 1, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 2, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 3, At(0, 0, 0))?.to_owned(), f1]) };
return Ok(V::list(vec![s3, s4, s5, s6]));
}

fn xsh_78_case_const_spread(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let base = image.constants[50].clone(); let f0 = V::str(s1); image.shape3.record([image.shape3.field(base.borrow(), 0, At(0, 0, 0))?.to_owned(), image.shape3.field(base.borrow(), 1, At(0, 0, 0))?.to_owned(), f0]) };
let mut s4 = { let base = s3.clone(); let f0 = V::int(s0); image.shape3.record([image.shape3.field(base.borrow(), 0, At(0, 0, 0))?.to_owned(), f0, image.shape3.field(base.borrow(), 2, At(0, 0, 0))?.to_owned()]) };
return Ok(V::list(vec![s3, s4]));
}

fn xsh_79_case_const_tags(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = (if (s0 > (0_i64)) { { image.constants[51].clone() } } else { { rt.list_at(image.constants[52].borrow(), rt.rem((s1.len() as i64), (2_i64), At(0, 19391, 19410))?, At(0, 19379, 19411))?.to_owned() } });
let mut s4 = (if same(s3.borrow(), image.constants[53].borrow()) { { image.constants[11].clone() } } else { { image.constants[54].clone() } });
return Ok(V::list(vec![{ let a0 = image.constants[55].borrow(); let prior = rt.enter_call(27, At(0, 19482, 19504)); let result = xsh_27_size_name(rt, image, a0); rt.leave_call(prior); result }?, { let a0 = s3.borrow(); let prior = rt.enter_call(27, At(0, 19506, 19523)); let result = xsh_27_size_name(rt, image, a0); rt.leave_call(prior); result }?, s4]));
}

fn xsh_80_byte_shift(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64) -> Result<i64, Exit> {
return Ok((rt.word_shr(s0, rt.mul(s1, (8_i64), At(0, 19600, 19609))?, At(0, 19585, 19610))? & (255_i64)));
}

fn xsh_81_byte_width(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
if (s0 < (0_i64)) { return Ok((1_i64));
 } else { return Ok((2_i64));
 }
unreachable!("a body without a value")
}

fn xsh_82_case_bytes_computed(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s4 = match { let a0 = { let mut items = Vec::new(); { let start = (0_i64); let end = (4_i64); let range = rt.range(start, end, At(0, 19919, 19927))?; for value in range { rt.poll(At(0, 19906, 19927))?; let mut s3 = value; let item = V::int({ let a0 = s0; let a1 = s3; let prior = rt.enter_call(80, At(0, 19885, 19905)); let result = xsh_80_byte_shift(rt, image, a0, a1); rt.leave_call(prior); result }?); items.push(item); } } V::list(items) }; rt.bytes_from_ints(a0.borrow(), At(0, 19868, 19929)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[56].clone() } };
let mut s6 = { let a0 = { let mut items = Vec::new(); { let start = (0_i64); let end = (2_i64); let range = rt.range(start, end, At(0, 20015, 20023))?; for value in range { rt.poll(At(0, 20002, 20023))?; let mut s5 = value; let item = match rt.bytes_pack_le(rt.add(s0, s5, At(0, 19980, 19989))?, (2_i64), At(0, 19966, 19993)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[57].clone() } }; items.push(item); } } V::list(items) }; rt.bytes_concat(a0.borrow(), At(0, 19952, 20025))? };
let mut s7 = match { let a0 = { let left = { let a0 = s0; let prior = rt.enter_call(81, At(0, 20052, 20065)); let result = xsh_81_byte_width(rt, image, a0); rt.leave_call(prior); result }?; let right = (1_i64); rt.add(left, right, At(0, 20052, 20069))? }; rt.bytes_zero(a0, At(0, 20041, 20070)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 20041, 20071))) };
let mut s9 = match { let a0 = s6.clone(); let a1 = { let left = { let a0 = s0; let prior = rt.enter_call(81, At(0, 20113, 20126)); let result = xsh_81_byte_width(rt, image, a0); rt.leave_call(prior); result }?; let right = (1_i64); rt.sub(left, right, At(0, 20113, 20130))? }; let a2 = match rt.bytes_pack_le((1_i64), (1_i64), At(0, 20132, 20151)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[56].clone() } }; rt.bytes_with(a0.borrow(), a1, a2.borrow(), At(0, 20088, 20159)) } { None => image.constants[56].clone(), Some(value) => { let s8 = value; s8.clone() } };
let mut s11 = match { let a0 = s6.clone(); let a1 = { let a0 = s0; let prior = rt.enter_call(81, At(0, 20202, 20215)); let result = xsh_81_byte_width(rt, image, a0); rt.leave_call(prior); result }?; let a2 = { let a0 = s0; let prior = rt.enter_call(81, At(0, 20217, 20230)); let result = xsh_81_byte_width(rt, image, a0); rt.leave_call(prior); result }?; rt.bytes_read_le(a0.borrow(), a1, a2) } { None => rt.sub((0_i64), (1_i64), At(0, 20235, 20237))?, Some(value) => { let s10 = value; s10 } };
let mut s12 = (if (s1 == "") { { image.constants[36].clone() } } else { { image.constants[37].clone() } });
let mut s13 = match { let a0 = s0; let a1 = { let a0 = s0; let prior = rt.enter_call(81, At(0, 20330, 20343)); let result = xsh_81_byte_width(rt, image, a0); rt.leave_call(prior); result }?; let a2 = s12.clone(); rt.bytes_pack_signed(a0, a1, a2.text(), At(0, 20309, 20351)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[56].clone() } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(8); let item = V::int(s4.borrow().count()); items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = V::int(s7.borrow().count()); items.push(item); let item = V::int(s9.borrow().count()); items.push(item); let item = V::int(s11); items.push(item); let item = V::int(s13.borrow().count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 20463, 20465))?), Some(value) => { let s14 = value; V::int(s14) } }; items.push(item); let item = match rt.byte_at(s9.borrow(), (1_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 20489, 20491))?), Some(value) => { let s15 = value; V::int(s15) } }; items.push(item); V::list(items) });
}

fn xsh_83_case_result_patterns(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s4 = { let subject = rt.parse_int_result(s1, At(0, 20701, 20717)); match subject.borrow().result_ok(false) { Some(value) => { let mut s3 = value.borrow().int(); { s3 } }, None => { { rt.sub((0_i64), (1_i64), At(0, 20735, 20737))? } } } };
let mut s6 = { let subject = { let result = { let endian = image.constants[36].clone(); rt.bytes_pack_signed(s0, (2_i64), endian.text(), At(0, 20773, 20806)) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s5 = value; { s5.borrow().count() } }, None => { { rt.sub((0_i64), (7_i64), At(0, 20829, 20831))? } } } };
let mut s7 = rt.sub((0_i64), (8_i64), At(0, 20850, 20852))?;
{ let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((300_i64))])).borrow(), At(0, 20873, 20898)); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s8 = value; s7 = s8.borrow().count();
 }, None => {  } } }
let mut s10 = { let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(rt.add(s0, (1_i64), At(0, 20980, 20985))?), V::int((2_i64))])).borrow(), At(0, 20963, 20990)); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s9 = value; { s9.borrow().count() } }, None => { { rt.sub((0_i64), (9_i64), At(0, 21013, 21015))? } } } };
let mut s13 = match present(match rt.bytes_with(image.constants[58].borrow(), (1_i64), image.constants[59].borrow(), At(0, 21032, 21067)) { None => V::null(), Some(value) => { let s11 = value; V::optional(rt.byte_at(s11.borrow(), (1_i64))) } }) { None => rt.sub((0_i64), (10_i64), At(0, 21083, 21086))?, Some(value) => { let s12 = value.borrow().int(); s12 } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(5); let item = V::int(s4); items.push(item); let item = V::int(s6); items.push(item); let item = V::int(s7); items.push(item); let item = V::int(s10); items.push(item); let item = V::int(s13); items.push(item); V::list(items) });
}

fn xsh_84_case_result_propagate(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return { let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((200_i64))])).borrow(), At(0, 21222, 21247)); rt.settle(result)? }; if let Some(value) = subject.borrow().result_ok(false) { let mut s3 = value; { Ok::<V, Exit>(V::list(vec![V::int(s3.borrow().count()), V::int((s1.len() as i64))])) } } else if let Some(value) = subject.borrow().result_err(false) { let mut s4 = value; { Err::<V, Exit>({ let error = s4; raise_value(error) }) } } else { unreachable!("a match that names every variant") } };
}

fn xsh_85_case_result_statements(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s5 = { let subject = { let result = { let endian = image.constants[36].clone(); rt.bytes_pack_signed(s0, (2_i64), endian.text(), At(0, 21434, 21467)) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s3 = value; { V::list(vec![V::int(s3.borrow().count()), match rt.byte_at(s3.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 21502, 21504))?), Some(value) => { let s4 = value; V::int(s4) } }]) } }, None => { { V::list(vec![V::int(rt.sub((0_i64), (1_i64), At(0, 21516, 21518))?)]) } } } };
{ let subject = rt.parse_int_result(s1, At(0, 21543, 21559)); match subject.borrow().result_ok(false) { Some(value) => { let mut s6 = value.borrow().int(); { let item = V::int(rt.mul(s6, (2_i64), At(0, 21574, 21583))?); rt.list_push(&mut s5, item); }
 }, None => { { let item = V::int(rt.sub((0_i64), (2_i64), At(0, 21608, 21610))?); rt.list_push(&mut s5, item); }
 } } }
{ let subject = V::int(s0); if same(subject.borrow(), (V::int((0_i64))).borrow()) { { let item = V::int((100_i64)); rt.list_push(&mut s5, item); }
 } else if same(subject.borrow(), (V::int((1_i64))).borrow()) { { let item = V::int((200_i64)); rt.list_push(&mut s5, item); }
 } else { { let item = V::int(rt.add((300_i64), s0, At(0, 21692, 21699))?); rt.list_push(&mut s5, item); }
 } }
return Ok(s5);
}

fn xsh_86_case_for_enumerate(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s4 = { let mut items = Vec::new(); { let start = (0_i64); let end = (4_i64); let range = rt.range(start, end, At(0, 21859, 21867))?; for value in range { rt.poll(At(0, 21846, 21867))?; let mut s3 = value; let item = { let f0 = V::str(s1); let f1 = V::int(rt.add(s0, s3, At(0, 21835, 21844))?); image.shape8.record([f1, f0]) }; items.push(item); } } V::list(items) };
let mut s5 = V::list(vec![V::int(s0)]);
{ let list = s4.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 21887, 21965))?; let mut s6 = position; position += 1; let mut s7 = value.to_owned(); { let item = V::int(rt.add(rt.mul(s6, image.shape8.field(s7.borrow(), 0, At(0, 21932, 21938))?.int(), At(0, 21924, 21938))?, (image.shape8.field(s7.borrow(), 1, At(0, 21941, 21949))?.text().len() as i64), At(0, 21924, 21960))?); rt.list_push(&mut s5, item); }
 } }
{ let list = image.constants[60].borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 21968, 22042))?; let mut s8 = position; position += 1; let mut s9 = value.to_owned(); { let item = V::int(rt.add(s8, (s9.text().len() as i64), At(0, 22014, 22037))?); rt.list_push(&mut s5, item); }
 } }
return Ok(s5);
}

fn xsh_87_case_for_enumerate_break(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (s1.len() as i64);
{ let list = V::list(vec![V::int(s0), V::int(rt.add(s0, (1_i64), At(0, 22166, 22171))?), V::int(rt.add(s0, (2_i64), At(0, 22173, 22178))?), V::int(rt.add(s0, (3_i64), At(0, 22180, 22185))?)]); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 22142, 22248))?; let mut s4 = position; position += 1; let mut s5 = value.int(); if (s4 == (2_i64)) { continue;
 }
s3 = { let value = rt.mul(s4, s5, At(0, 22231, 22244))?; rt.add(s3, value, At(0, 22222, 22245))? };
 } }
{ let list = image.constants[61].borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 22251, 22342))?; let mut s6 = position; position += 1; let mut s7 = value.int(); if (s6 == (1_i64)) { break;
 }
s3 = { let value = rt.add(s6, s7, At(0, 22325, 22338))?; rt.add(s3, value, At(0, 22316, 22339))? };
 } }
return Ok(s3);
}

fn xsh_88_case_for_map(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::list(vec![V::int(s0), V::int((s1.len() as i64))]);
{ let entries = rt.map_entries(image.constants[62].borrow()); for (key, value) in entries { rt.poll(At(0, 22441, 22525))?; let mut s4 = key; let mut s5 = value.borrow().int(); { let item = V::int(rt.add(rt.add(rt.mul((s4.text().len() as i64), (100_i64), At(0, 22488, 22508))?, s5, At(0, 22488, 22516))?, s0, At(0, 22488, 22520))?); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[63].borrow()); for (key, value) in entries { rt.poll(At(0, 22528, 22611))?; let mut s6 = key; let mut s7 = value.borrow().int(); { let item = V::int(rt.add(rt.mul(s7, (1000_i64), At(0, 22577, 22589))?, (s6.text().len() as i64), At(0, 22577, 22606))?); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[64].borrow()); for (key, value) in entries { rt.poll(At(0, 22614, 22683))?; let mut s8 = key;  { let item = V::int((s8.text().len() as i64)); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[65].borrow()); for (key, value) in entries { rt.poll(At(0, 22686, 22748))?;  let mut s9 = value.borrow().int(); { let item = V::int(s9); rt.list_push(&mut s3, item); }
 } }
return Ok(s3);
}

fn xsh_89_case_method_results(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = image.constants[66].clone();
let mut s4 = V::empty_list();
let mut s5 = image.constants[67].clone();
{ let item = (if rt.bytes_starts_with(s5.borrow(), image.constants[68].borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s4, item); }
{ let item = (if rt.bytes_starts_with(s5.borrow(), image.constants[69].borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s4, item); }
{ let item = (if rt.bytes_ends_with(s5.borrow(), image.constants[69].borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s4, item); }
{ let item = match rt.bytes_find(s5.borrow(), image.constants[70].borrow(), 0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 23164, 23166))?), Some(value) => { let s6 = value; V::int(s6) } }; rt.list_push(&mut s4, item); }
{ let item = match rt.bytes_find(s5.borrow(), image.constants[70].borrow(), (3_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 23208, 23210))?), Some(value) => { let s10 = value; V::int(s10) } }; rt.list_push(&mut s4, item); }
{ let item = match rt.bytes_find(s5.borrow(), image.constants[71].borrow(), 0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 23242, 23244))?), Some(value) => { let s11 = value; V::int(s11) } }; rt.list_push(&mut s4, item); }
{ let item = match rt.bytes_find(s5.borrow(), (V::bytes(s1.as_bytes())).borrow(), s0) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 23302, 23304))?), Some(value) => { let s15 = value; V::int(s15) } }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = rt.list_get(s3.borrow(), s0); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s16 = value.borrow().int(); { V::int(s16) } }, None => { { V::int(rt.sub((0_i64), (1_i64), At(0, 23365, 23367))?) } } } }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = rt.list_get(s3.borrow(), (2_i64)); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s17 = value.borrow().int(); { V::int(s17) } }, None => { { V::int(rt.sub((0_i64), (1_i64), At(0, 23430, 23432))?) } } } }; rt.list_push(&mut s4, item); }
{ let subject = { let result = rt.list_get(s3.borrow(), rt.add(s0, (1_i64), At(0, 23467, 23472))?); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s18 = value.borrow().int(); { let item = V::int(s18); rt.list_push(&mut s4, item); }
 }, None => {  } } }
let mut s19 = match rt.list_get(s3.borrow(), (1_i64)).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 23508, 23521))) };
{ let item = V::int(s19); rt.list_push(&mut s4, item); }
let mut s20 = V::empty_map();
{ let key = (1_i64); let value = V::int((7_i64)); rt.int_map_store(&mut s20, key, value); }
{ let key = (2_i64); let value = V::int(s0); rt.int_map_store(&mut s20, key, value); }
{ let item = match image.constants[72].borrow().text_entry("a") { Some(value) => value.to_owned(), None => V::int(rt.sub((0_i64), (3_i64), At(0, 23640, 23642))?) }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = rt.text_map_get(image.constants[73].borrow(), "zz"); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s21 = value.borrow().int(); { V::int(s21) } }, None => { { V::int(rt.sub((0_i64), (4_i64), At(0, 23713, 23715))?) } } } }; rt.list_push(&mut s4, item); }
{ let item = match rt.int_map_get(s20.borrow(), (2_i64)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 23729, 23743))) }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = rt.int_map_get(s20.borrow(), (9_i64)); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s22 = value.borrow().int(); { V::int(s22) } }, None => { { V::int(rt.sub((0_i64), (5_i64), At(0, 23805, 23807))?) } } } }; rt.list_push(&mut s4, item); }
{ let item = V::int(((match rt.text_map_get(image.constants[74].borrow(), "ab") { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 23821, 23836))) }).borrow().text().len() as i64)); rt.list_push(&mut s4, item); }
{ let item = match rt.text_find(s1, "a", s0) { None => V::int(rt.sub((0_i64), (6_i64), At(0, 23888, 23890))?), Some(value) => { let s26 = value; V::int(s26) } }; rt.list_push(&mut s4, item); }
{ let item = match rt.text_find(s1, "a", (2_i64)) { None => V::int(rt.sub((0_i64), (6_i64), At(0, 23930, 23932))?), Some(value) => { let s30 = value; V::int(s30) } }; rt.list_push(&mut s4, item); }
{ let item = V::int(((rt.bytes_hex(s5.borrow())).borrow().text().len() as i64)); rt.list_push(&mut s4, item); }
{ let item = V::int(((rt.text_replace(s1, "a", "xy")).borrow().text().len() as i64)); rt.list_push(&mut s4, item); }
return Ok::<V, Exit>(s4);
}

pub const NATIVE: &[Native<Image>] = &[
    Native { index: 0, name: "case_copies", depth: 1, fallible: true, run: |rt, image, args| xsh_0_case_copies(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 1, name: "checked", depth: 1, fallible: true, run: |rt, image, args| xsh_1_checked(rt, image, args.at(0).int()).map(V::int) },
    Native { index: 2, name: "case_kept_result", depth: 2, fallible: true, run: |rt, image, args| xsh_2_case_kept_result(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 3, name: "case_result_items", depth: 2, fallible: true, run: |rt, image, args| xsh_3_case_result_items(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 4, name: "case_result_choice", depth: 2, fallible: true, run: |rt, image, args| xsh_4_case_result_choice(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 5, name: "case_result_record", depth: 2, fallible: false, run: |rt, image, args| xsh_5_case_result_record(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 6, name: "case_unsigned_let", depth: 1, fallible: false, run: |rt, image, args| xsh_6_case_unsigned_let(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 7, name: "case_unsigned_assign", depth: 1, fallible: false, run: |rt, image, args| xsh_7_case_unsigned_assign(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 8, name: "case_parts", depth: 1, fallible: false, run: |rt, image, args| xsh_8_case_parts(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 9, name: "case_call_order", depth: 2, fallible: true, run: |rt, image, args| xsh_9_case_call_order(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 10, name: "case_written_list", depth: 1, fallible: false, run: |rt, image, args| xsh_10_case_written_list(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 11, name: "case_kept_items", depth: 1, fallible: false, run: |rt, image, args| xsh_11_case_kept_items(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 12, name: "case_guard", depth: 1, fallible: false, run: |rt, image, args| xsh_12_case_guard(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 13, name: "case_find", depth: 1, fallible: false, run: |rt, image, args| xsh_13_case_find(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 14, name: "case_edges", depth: 1, fallible: false, run: |rt, image, args| xsh_14_case_edges(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 15, name: "propagated", depth: 2, fallible: true, run: |rt, image, args| xsh_15_propagated(rt, image, args.at(0).int()).map(V::int) },
    Native { index: 16, name: "returned", depth: 3, fallible: true, run: |rt, image, args| xsh_16_returned(rt, image, args.at(0).int()).map(V::int) },
    Native { index: 17, name: "held", depth: 3, fallible: true, run: |rt, image, args| xsh_17_held(rt, image, args.at(0).int()).map(V::int) },
    Native { index: 18, name: "stated", depth: 4, fallible: true, run: |rt, image, args| xsh_18_stated(rt, image, args.at(0).int()).map(|()| V::unit()) },
    Native { index: 19, name: "case_path_returned", depth: 4, fallible: true, run: |rt, image, args| xsh_19_case_path_returned(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 20, name: "case_path_kept", depth: 4, fallible: true, run: |rt, image, args| xsh_20_case_path_kept(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 21, name: "case_path_stated", depth: 5, fallible: true, run: |rt, image, args| xsh_21_case_path_stated(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 22, name: "case_path_handled", depth: 4, fallible: true, run: |rt, image, args| xsh_22_case_path_handled(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 23, name: "case_path_unpropagated", depth: 4, fallible: true, run: |rt, image, args| xsh_23_case_path_unpropagated(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 24, name: "case_spin", depth: 1, fallible: false, run: |rt, image, args| xsh_24_case_spin(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 25, name: "size_of", depth: 1, fallible: false, run: |rt, image, args| xsh_25_size_of(rt, image, args.at(0).text(), args.or(1, &image.constants[4]).int(), args.or(2, &image.constants[5])) },
    Native { index: 26, name: "moved", depth: 1, fallible: false, run: |rt, image, args| xsh_26_moved(rt, image, args.at(0).to_owned(), args.at(1).int(), args.or(2, &image.constants[6]).text()) },
    Native { index: 27, name: "size_name", depth: 1, fallible: false, run: |rt, image, args| xsh_27_size_name(rt, image, args.at(0)) },
    Native { index: 28, name: "case_variants", depth: 2, fallible: false, run: |rt, image, args| xsh_28_case_variants(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 29, name: "case_record_stores", depth: 2, fallible: false, run: |rt, image, args| xsh_29_case_record_stores(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 30, name: "wound", depth: 1, fallible: false, run: |rt, image, args| xsh_30_wound(rt, image, args.at(0).to_owned(), args.at(1).int()) },
    Native { index: 31, name: "case_record_handed", depth: 2, fallible: false, run: |rt, image, args| xsh_31_case_record_handed(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 32, name: "case_bytes", depth: 1, fallible: false, run: |rt, image, args| xsh_32_case_bytes(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 33, name: "case_byte_overflow", depth: 1, fallible: false, run: |rt, image, args| xsh_33_case_byte_overflow(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 34, name: "case_division", depth: 1, fallible: false, run: |rt, image, args| xsh_34_case_division(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 35, name: "case_regex", depth: 1, fallible: false, run: |rt, image, args| xsh_35_case_regex(rt, image, args.at(0).int(), args.at(1).text()).map(V::bool) },
    Native { index: 36, name: "case_numbers", depth: 1, fallible: false, run: |rt, image, args| xsh_36_case_numbers(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 37, name: "lookup", depth: 1, fallible: false, run: |rt, image, args| xsh_37_lookup(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 38, name: "case_optional_binding", depth: 2, fallible: false, run: |rt, image, args| xsh_38_case_optional_binding(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 39, name: "case_from_end", depth: 1, fallible: false, run: |rt, image, args| xsh_39_case_from_end(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 40, name: "case_decode", depth: 1, fallible: false, run: |rt, image, args| xsh_40_case_decode(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 41, name: "case_decode_error", depth: 1, fallible: true, run: |rt, image, args| xsh_41_case_decode_error(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 42, name: "case_ranges", depth: 1, fallible: false, run: |rt, image, args| xsh_42_case_ranges(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 43, name: "case_range_ends", depth: 1, fallible: false, run: |rt, image, args| xsh_43_case_range_ends(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 44, name: "case_map_index", depth: 1, fallible: false, run: |rt, image, args| xsh_44_case_map_index(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 45, name: "case_join", depth: 1, fallible: false, run: |rt, image, args| xsh_45_case_join(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 46, name: "case_constant_records", depth: 1, fallible: false, run: |rt, image, args| xsh_46_case_constant_records(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 49, name: "case_record_field_order", depth: 1, fallible: false, run: |rt, image, args| xsh_49_case_record_field_order(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 50, name: "record_list_item", depth: 1, fallible: true, run: |rt, image, args| xsh_50_record_list_item(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 51, name: "case_record_direct_list", depth: 2, fallible: true, run: |rt, image, args| xsh_51_case_record_direct_list(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 52, name: "record_mixed_item", depth: 1, fallible: true, run: |rt, image, args| xsh_52_record_mixed_item(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 53, name: "case_record_mixed_consumer", depth: 2, fallible: true, run: |rt, image, args| xsh_53_case_record_mixed_consumer(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 54, name: "record_narrow", depth: 1, fallible: false, run: |rt, image, args| xsh_54_record_narrow(rt, image, args.at(0)) },
    Native { index: 55, name: "case_record_width", depth: 2, fallible: false, run: |rt, image, args| xsh_55_case_record_width(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 56, name: "long_list_item", depth: 1, fallible: true, run: |rt, image, args| xsh_56_long_list_item(rt, image, args.at(0).int(), args.at(1).int(), args.at(2).text()) },
    Native { index: 57, name: "case_long_list", depth: 2, fallible: true, run: |rt, image, args| xsh_57_case_long_list(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 58, name: "case_long_nested", depth: 1, fallible: false, run: |rt, image, args| xsh_58_case_long_nested(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 59, name: "case_long_record_snapshots", depth: 2, fallible: false, run: |rt, image, args| xsh_59_case_long_record_snapshots(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 60, name: "case_list_shapes", depth: 1, fallible: false, run: |rt, image, args| xsh_60_case_list_shapes(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 61, name: "long_word", depth: 1, fallible: false, run: |rt, image, args| xsh_61_long_word(rt, image, args.or(0, &image.constants[31]).int(), args.or(1, &image.constants[32]).text()) },
    Native { index: 62, name: "case_long_checks_defaults", depth: 2, fallible: true, run: |rt, image, args| xsh_62_case_long_checks_defaults(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 63, name: "case_word_ops", depth: 1, fallible: false, run: |rt, image, args| xsh_63_case_word_ops(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 64, name: "case_word_shift_count", depth: 1, fallible: false, run: |rt, image, args| xsh_64_case_word_shift_count(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 65, name: "case_bytes_reads", depth: 1, fallible: false, run: |rt, image, args| xsh_65_case_bytes_reads(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 66, name: "case_bytes_sum", depth: 1, fallible: false, run: |rt, image, args| xsh_66_case_bytes_sum(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 67, name: "case_bytes_slice", depth: 1, fallible: false, run: |rt, image, args| xsh_67_case_bytes_slice(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 68, name: "case_bytes_pack", depth: 1, fallible: true, run: |rt, image, args| xsh_68_case_bytes_pack(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 69, name: "case_bytes_pack_errors", depth: 1, fallible: false, run: |rt, image, args| xsh_69_case_bytes_pack_errors(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 70, name: "error_make", depth: 1, fallible: false, run: |rt, image, args| xsh_70_error_make(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 71, name: "case_error_raised", depth: 2, fallible: true, run: |rt, image, args| xsh_71_case_error_raised(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 72, name: "case_error_branch", depth: 1, fallible: true, run: |rt, image, args| xsh_72_case_error_branch(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 73, name: "case_error_fallback", depth: 3, fallible: false, run: |rt, image, args| xsh_73_case_error_fallback(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 74, name: "case_discard_comp", depth: 1, fallible: false, run: |rt, image, args| xsh_74_case_discard_comp(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 75, name: "case_bytes_module", depth: 1, fallible: true, run: |rt, image, args| xsh_75_case_bytes_module(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 76, name: "case_bytes_module_errors", depth: 1, fallible: false, run: |rt, image, args| xsh_76_case_bytes_module_errors(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 77, name: "case_record_spread", depth: 1, fallible: false, run: |rt, image, args| xsh_77_case_record_spread(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 78, name: "case_const_spread", depth: 1, fallible: false, run: |rt, image, args| xsh_78_case_const_spread(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 79, name: "case_const_tags", depth: 2, fallible: false, run: |rt, image, args| xsh_79_case_const_tags(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 80, name: "byte_shift", depth: 1, fallible: false, run: |rt, image, args| xsh_80_byte_shift(rt, image, args.at(0).int(), args.at(1).int()).map(V::int) },
    Native { index: 81, name: "byte_width", depth: 1, fallible: false, run: |rt, image, args| xsh_81_byte_width(rt, image, args.at(0).int()).map(V::int) },
    Native { index: 82, name: "case_bytes_computed", depth: 2, fallible: true, run: |rt, image, args| xsh_82_case_bytes_computed(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 83, name: "case_result_patterns", depth: 1, fallible: true, run: |rt, image, args| xsh_83_case_result_patterns(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 84, name: "case_result_propagate", depth: 1, fallible: true, run: |rt, image, args| xsh_84_case_result_propagate(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 85, name: "case_result_statements", depth: 1, fallible: false, run: |rt, image, args| xsh_85_case_result_statements(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 86, name: "case_for_enumerate", depth: 1, fallible: false, run: |rt, image, args| xsh_86_case_for_enumerate(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 87, name: "case_for_enumerate_break", depth: 1, fallible: false, run: |rt, image, args| xsh_87_case_for_enumerate_break(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 88, name: "case_for_map", depth: 1, fallible: false, run: |rt, image, args| xsh_88_case_for_map(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 89, name: "case_method_results", depth: 1, fallible: true, run: |rt, image, args| xsh_89_case_method_results(rt, image, args.at(0).int(), args.at(1).text()) },
];
