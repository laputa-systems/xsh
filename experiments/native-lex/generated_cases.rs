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
        let mut constants = Vec::with_capacity(77);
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
        constants.push(V::list(vec![V::int(1_i64), V::int(2_i64), V::int(3_i64)]));
        constants.push(V::list(vec![V::int(1_i64), V::int(2_i64), V::int(3_i64), V::int(4_i64), V::int(5_i64), V::int(6_i64), V::int(7_i64), V::int(8_i64), V::int(9_i64), V::int(10_i64), V::int(11_i64), V::int(12_i64), V::int(13_i64), V::int(14_i64), V::int(15_i64), V::int(16_i64), V::int(17_i64), V::int(18_i64), V::int(19_i64), V::int(20_i64), V::int(21_i64), V::int(22_i64), V::int(23_i64), V::int(24_i64), V::int(25_i64), V::int(26_i64), V::int(27_i64), V::int(28_i64), V::int(29_i64)]));
        constants.push(rt.prepared(80, 2182)?);
        constants.push(rt.prepared(80, 2185)?);
        constants.push(rt.prepared(80, 2197)?);
        constants.push(V::str("diff"));
        constants.push(rt.prepared(80, 2207)?);
        constants.push(V::bytes(&[]));
        constants.push(V::bytes(&[120]));
        constants.push(V::bytes(&[97, 98, 99, 100]));
        constants.push(V::bytes(&[88, 89]));
        constants.push(V::list(vec![V::str("ab"), V::str("cd")]));
        constants.push(V::list(vec![V::int(5_i64), V::int(6_i64), V::int(7_i64), V::int(8_i64)]));
        constants.push(rt.prepared(89, 2587)?);
        constants.push(rt.prepared(89, 2599)?);
        constants.push(rt.prepared(89, 2609)?);
        constants.push(rt.prepared(89, 2615)?);
        constants.push(V::list(vec![V::int(10_i64), V::int(20_i64), V::int(30_i64)]));
        constants.push(V::bytes(&[97, 98, 99, 100, 101, 102]));
        constants.push(V::bytes(&[97, 98, 99]));
        constants.push(V::bytes(&[100, 101, 102]));
        constants.push(V::bytes(&[99, 100]));
        constants.push(V::bytes(&[122, 122]));
        constants.push(rt.prepared(90, 2772)?);
        constants.push(rt.prepared(90, 2781)?);
        constants.push(rt.prepared(90, 2821)?);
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
while (s5 < s3.borrow().count()) { rt.poll_while(At(0, 947, 1008))?; { let item = V::int(s5); rt.list_push(&mut s4, item); }
s5 = { let value = (1_i64); rt.add(s5, value, At(0, 995, 1006))? };
 }
if (s0 == (1_i64)) { { let key = rt.add(s5, (1_i64), At(0, 1029, 1039))?; let value = V::int(rt.add((9223372036854775807_i64), s5, At(0, 1043, 1071))?); rt.list_store(&mut s4, key, value, At(0, 1023, 1071))?; }
 }
if (s0 == (2_i64)) { { let key = rt.add((9223372036854775807_i64), s5, At(0, 1094, 1122))?; let value = V::int(rt.list_at(s4.borrow(), rt.add(s5, (1_i64), At(0, 1132, 1142))?, At(0, 1126, 1143))?.int()); rt.list_store(&mut s4, key, value, At(0, 1088, 1143))?; }
 }
if (s0 == (3_i64)) { s5 = rt.sub(rt.list_at(s4.borrow(), rt.add(s5, (1_i64), At(0, 1175, 1185))?, At(0, 1169, 1186))?.int(), rt.list_at(s4.borrow(), rt.add(s5, (2_i64), At(0, 1195, 1205))?, At(0, 1189, 1206))?.int(), At(0, 1169, 1206))?;
 }
let mut s6 = s4.clone();
{ let key = (0_i64); let value = V::int((100_i64)); rt.list_store(&mut s4, key, value, At(0, 1232, 1247))?; }
{ let item = V::int((200_i64)); rt.list_push(&mut s4, item); }
let mut s7 = V::empty_map();
{ let key = (1_i64); let value = V::int((1_i64)); rt.int_map_store(&mut s7, key, value); }
let mut s8 = s7.clone();
{ let key = (1_i64); let value = V::int((2_i64)); rt.int_map_store(&mut s7, key, value); }
{ let key = (2_i64); let value = V::int((3_i64)); rt.int_map_store(&mut s7, key, value); }
let mut s9 = (0_i64);
{ let list = s4.clone(); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 1383, 1435))?; position += 1; let mut s10 = value.int(); { let key = (1_i64); let value = V::int(s10); rt.list_store(&mut s4, key, value, At(0, 1403, 1419))?; }
s9 = { let value = s10; rt.add(s9, value, At(0, 1420, 1433))? };
 } }
return Ok({ let f0 = s6; let f1 = s4; let f2 = s8; let f3 = s7; let f4 = V::int(s9); image.shape0.record([f1, f0, f3, f2, f4]) });
}

fn xsh_1_checked(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
if (s0 < (2_i64)) { return Err::<i64, Exit>({ let s2 = image.constants[0].clone(); { let s3 = s0; raise("Case", "Case", "Failed", vec![("message", s2), ("code", V::int(s3))]) } });
 }
return Ok::<i64, Exit>(s0);
}

fn xsh_2_case_kept_result(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let result = { let a0 = s0; let prior = rt.enter_call(1, At(0, 1783, 1793)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1783, 1793))) }.map(V::int); rt.settle(result)? };
let mut s4 = match { let a0 = (s1.len() as i64); let prior = rt.enter_call(1, At(0, 1808, 1832)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1808, 1832))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 1808, 1833))) };
if (s0 == (7_i64)) { return unwrap(s3).map(|value| value.borrow().int());
 }
return Ok::<i64, Exit>(s4);
}

fn xsh_3_case_result_items(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = V::empty_list();
{ let item = { let result = { let a0 = s0; let prior = rt.enter_call(1, At(0, 1963, 1973)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1963, 1973))) }.map(V::int); rt.settle(result)? }; rt.list_push(&mut s3, item); }
{ let item = { let result = { let a0 = (s1.len() as i64); let prior = rt.enter_call(1, At(0, 1987, 2011)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1987, 2011))) }.map(V::int); rt.settle(result)? }; rt.list_push(&mut s3, item); }
return Ok::<i64, Exit>(rt.add(s3.borrow().count(), match unwrap(rt.list_at(s3.borrow(), (0_i64), At(0, 2033, 2041))?.to_owned()).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (40_i64) } }, At(0, 2018, 2048))?);
}

fn xsh_4_case_result_choice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if (s1 == "") { { { let result = { let a0 = s0; let prior = rt.enter_call(1, At(0, 2144, 2154)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 2144, 2154))) }.map(V::int); rt.settle(result)? } } } else { { { let result = { let a0 = (3_i64); let prior = rt.enter_call(1, At(0, 2164, 2174)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 2164, 2174))) }.map(V::int); rt.settle(result)? } } });
return Ok::<i64, Exit>(rt.add(match unwrap(s3).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (100_i64) } }, (1_i64), At(0, 2182, 2201))?);
}

fn xsh_5_case_result_record(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let f0 = { let result = { let a0 = s0; let prior = rt.enter_call(1, At(0, 2269, 2279)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 2269, 2279))) }.map(V::int); rt.settle(result)? }; let f1 = V::int((s1.len() as i64)); image.shape1.record([f0, f1]) });
}

fn xsh_6_case_unsigned_let(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let value = rt.sub(s0, (2_i64), At(0, 2379, 2384))?; rt.unsigned(value, "value", "UInt", At(0, 2362, 2385))? };
return Ok(rt.add(s3, (s1.len() as i64), At(0, 2387, 2409))?);
}

fn xsh_7_case_unsigned_assign(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let value = (s1.len() as i64); rt.unsigned(value, "value", "UInt", At(0, 2469, 2502))? };
s3 = { let value = s0; rt.unsigned(value, "assignment", "UInt", At(0, 2504, 2513))? };
s3 = { let value = { let value = (1_i64); rt.sub(s3, value, At(0, 2515, 2525))? }; rt.unsigned(value, "assignment", "UInt", At(0, 2515, 2525))? };
return Ok(s3);
}

fn xsh_8_case_parts(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok(rt.add((rt.split(s1, "")).borrow().count(), rt.mul((rt.split(s1, ",")).borrow().count(), s0, At(0, 2604, 2629))?, At(0, 2581, 2629))?);
}

fn xsh_9_case_call_order(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(1, At(0, 2781, 2791)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 2781, 2791))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2781, 2792))) }; let right = match { let a0 = rt.sub((s1.len() as i64), (1_i64), At(0, 2803, 2822))?; let prior = rt.enter_call(1, At(0, 2795, 2823)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 2795, 2823))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2795, 2824))) }; rt.add(left, right, At(0, 2781, 2824))? });
}

fn xsh_10_case_written_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::list(vec![V::int(s0), V::int((2_i64))]);
{ let list = s3.clone(); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 2979, 3062))?; position += 1; let mut s4 = value.int(); { let item = V::int(rt.add(s4, (s1.len() as i64), At(0, 3016, 3039))?); rt.list_push(&mut s3, item); }
{ let key = (0_i64); let value = V::int((9_i64)); rt.list_store(&mut s3, key, value, At(0, 3045, 3059))?; }
 } }
return Ok(s3);
}

fn xsh_11_case_kept_items(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::list(vec![rt.split(s1, ","), V::list(vec![V::str(s1)])]);
return Ok({ let mut items = Vec::new(); { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 3178, 3193))?; position += 1; let mut s4 = value; { let list = s4; let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 3194, 3209))?; position += 1; let mut s5 = value; if ((s5.text().len() as i64) != s0) { let item = s5.to_owned(); items.push(item); } } } } } V::list(items) });
}

fn xsh_12_case_guard(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, ",");
let mut s4 = match s3.borrow().get(s0) { Some(value) => value.to_owned(), None => { return Ok(image.constants[1].clone());
 unreachable!("a guard body that ends") } };
return Ok(s4);
}

fn xsh_13_case_find(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok(match find(s1, "b") { None => { s0 }, Some(value) => { let s3 = value; { rt.mul({ let s4 = s3; s4 }, (2_i64), At(0, 3469, 3482))? } } });
}

fn xsh_14_case_edges(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if s1.starts_with("a") { { (1_i64) } } else { { (0_i64) } });
let mut s4 = (if s1.ends_with("b") { { (2_i64) } } else { { (0_i64) } });
return Ok(rt.add(rt.add(s3, s4, At(0, 3740, 3752))?, s0, At(0, 3740, 3756))?);
}

fn xsh_15_propagated(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(1, At(0, 3896, 3906)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 3896, 3906))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3896, 3907))) }; let right = (1_i64); rt.add(left, right, At(0, 3896, 3911))? });
}

fn xsh_16_returned(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
return { let a0 = rt.sub(s0, (1_i64), At(0, 3966, 3971))?; let prior = rt.enter_call(15, At(0, 3955, 3972)); let result = xsh_15_propagated(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 15, At(0, 3955, 3972))) };
}

fn xsh_17_held(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let mut s2 = { let result = { let a0 = s0; let prior = rt.enter_call(15, At(0, 4026, 4039)); let result = xsh_15_propagated(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 15, At(0, 4026, 4039))) }.map(V::int); rt.settle(result)? };
return unwrap(s2).map(|value| value.borrow().int());
}

fn xsh_18_stated(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<(), Exit> {
if (match { let a0 = s0; let prior = rt.enter_call(16, At(0, 4105, 4116)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 4105, 4116))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4105, 4117))) } < (0_i64)) { return Err::<(), Exit>(failure("negative"));
 }
return Ok(());
}

fn xsh_19_case_path_returned(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(16, At(0, 4190, 4201)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 4190, 4201))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4190, 4202))) }; let right = match { let a0 = (s1.len() as i64); let prior = rt.enter_call(16, At(0, 4205, 4230)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 4205, 4230))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4205, 4231))) }; rt.add(left, right, At(0, 4190, 4231))? });
}

fn xsh_20_case_path_kept(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(17, At(0, 4297, 4304)); let result = xsh_17_held(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 17, At(0, 4297, 4304))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4297, 4305))) }; let right = match { let a0 = (s1.len() as i64); let prior = rt.enter_call(17, At(0, 4308, 4329)); let result = xsh_17_held(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 17, At(0, 4308, 4329))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4308, 4330))) }; rt.add(left, right, At(0, 4297, 4330))? });
}

fn xsh_21_case_path_stated(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
match { let a0 = s0; let prior = rt.enter_call(18, At(0, 4403, 4412)); let result = xsh_18_stated(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 18, At(0, 4403, 4412))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4403, 4413))) };
match { let a0 = (s1.len() as i64); let prior = rt.enter_call(18, At(0, 4415, 4438)); let result = xsh_18_stated(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 18, At(0, 4415, 4438))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4415, 4439))) };
return Ok::<i64, Exit>(s0);
}

fn xsh_22_case_path_handled(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(16, At(0, 4598, 4609)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 4598, 4609))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; match { let a0 = s0; let prior = rt.enter_call(1, At(0, 4613, 4623)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 4613, 4623))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4613, 4624))) } } }; let right = (s1.len() as i64); rt.add(left, right, At(0, 4597, 4643))? });
}

fn xsh_23_case_path_unpropagated(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
if (s1 == "") { return { let a0 = s0; let prior = rt.enter_call(1, At(0, 4721, 4731)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 4721, 4731))) };
 }
return { let a0 = s0; let prior = rt.enter_call(16, At(0, 4750, 4761)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 4750, 4761))) };
}

fn xsh_24_case_spin(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (0_i64);
while ((s1 == "spin") || ((s3 < s0) && (s3 < (3_i64)))) { rt.poll_while(At(0, 4825, 4922))?; s3 = (if (s3 < (1000_i64)) { { rt.add(s3, (1_i64), At(0, 4899, 4907))? } } else { { (0_i64) } });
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
{ let value = { let value = s1; let old = image.shape2.field(s4.borrow(), 4, At(0, 5297, 5314))?.int(); V::int(rt.add(old, value, At(0, 5297, 5314))?) }; image.shape2.store(&mut s4, 4, value, At(0, 5297, 5314))?; }
{ let value = { let value = V::str(s2); V::concat(&[image.shape2.field(s4.borrow(), 0, At(0, 5316, 5333))?.text(), value.text()]) }; image.shape2.store(&mut s4, 0, value, At(0, 5316, 5333))?; }
{ let item = V::int(s1); image.shape2.push(&mut s4, 2, item, At(0, 5335, 5353))?; }
{ let value = V::str(s2); image.shape2.store(&mut s4, 1, value, At(0, 5355, 5371))?; }
return Ok(s4);
}

fn xsh_27_size_name(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
return Ok({ let subject = s0.to_owned(); if subject.borrow().is("Empty") { { image.constants[7].clone() } } else if subject.borrow().is("Short") { { image.constants[8].clone() } } else if subject.borrow().is("Long") { { image.constants[9].clone() } } else { unreachable!("a match that names every variant") } });
}

fn xsh_28_case_variants(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[5].borrow(); let prior = rt.enter_call(25, At(0, 5560, 5573)); let result = xsh_25_size_of(rt, image, a0, a1, a2); rt.leave_call(prior); result }?;
let mut s6 = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[10].borrow(); let prior = rt.enter_call(25, At(0, 5588, 5618)); let result = xsh_25_size_of(rt, image, a0, a1, a2); rt.leave_call(prior); result }?;
let mut s7 = (if same(s3.borrow(), s6.borrow()) { { image.constants[11].clone() } } else { { image.constants[12].clone() } });
let mut s8 = (if (s0 > (1_i64)) { { image.constants[13].clone() } } else { { image.constants[14].clone() } });
if (!same(s3.borrow(), s8.borrow()) && !s3.borrow().is("Short")) { return Ok(V::concat(&[({ let a0 = s3.borrow(); let prior = rt.enter_call(27, At(0, 5742, 5757)); let result = xsh_27_size_name(rt, image, a0); rt.leave_call(prior); result }?).borrow().text(), "!", s7.text()]));
 }
return Ok(V::concat(&[({ let a0 = s3.borrow(); let prior = rt.enter_call(27, At(0, 5812, 5827)); let result = xsh_27_size_name(rt, image, a0); rt.leave_call(prior); result }?).borrow().text(), s7.text(), ({ let a0 = { let a0 = s1; let a1 = s0; let a2 = image.constants[5].borrow(); let prior = rt.enter_call(25, At(0, 5847, 5863)); let result = xsh_25_size_of(rt, image, a0, a1, a2); rt.leave_call(prior); result }?; let prior = rt.enter_call(27, At(0, 5837, 5864)); let result = xsh_27_size_name(rt, image, a0.borrow()); rt.leave_call(prior); result }?).borrow().text()]));
}

fn xsh_29_case_record_stores(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[15].clone(); let f1 = V::int((1_i64)); let f2 = V::str(s1); let f3 = V::empty_list(); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
{ let value = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[5].borrow(); let prior = rt.enter_call(25, At(0, 6083, 6096)); let result = xsh_25_size_of(rt, image, a0, a1, a2); rt.leave_call(prior); result }?; image.shape2.store(&mut s4, 3, value, At(0, 6069, 6097))?; }
{ let value = { let value = s0; let old = image.shape2.field(s4.borrow(), 4, At(0, 6099, 6117))?.int(); V::int(rt.add(old, value, At(0, 6099, 6117))?) }; image.shape2.store(&mut s4, 4, value, At(0, 6099, 6117))?; }
{ let value = { let value = (1_i64); let old = image.shape2.field(s4.borrow(), 4, At(0, 6119, 6137))?.int(); V::int(rt.sub(old, value, At(0, 6119, 6137))?) }; image.shape2.store(&mut s4, 4, value, At(0, 6119, 6137))?; }
let mut s5 = { let a0 = s4.clone(); let a1 = s0; let a2 = "moved"; let prior = rt.enter_call(26, At(0, 6151, 6167)); let result = xsh_26_moved(rt, image, a0, a1, a2); rt.leave_call(prior); result }?;
{ let value = image.shape2.field(s5.borrow(), 2, At(0, 6184, 6194))?.to_owned(); image.shape2.store(&mut s4, 2, value, At(0, 6170, 6195))?; }
{ let item = V::int(s0); image.shape2.push(&mut s4, 2, item, At(0, 6197, 6216))?; }
return Ok(V::list(vec![s3, s4, s5.clone(), { let a0 = s5.clone(); let a1 = (1_i64); let a2 = "again"; let prior = rt.enter_call(26, At(0, 6241, 6270)); let result = xsh_26_moved(rt, image, a0, a1, a2); rt.leave_call(prior); result }?]));
}

fn xsh_30_wound(rt: &mut Runtime<'_>, image: &Image, p0: V, s1: i64) -> Result<V, Exit> {
let s0 = p0.borrow();
let k0 = image.shape2.field(s0, 4, At(0, 6376, 6387))?.int();
let k1 = image.shape2.field(s0, 0, At(0, 6389, 6399))?.to_owned();
let k2 = image.shape2.field(s0, 2, At(0, 6430, 6440))?.to_owned();
let mut s3 = p0;
{ let value = V::int(s1); image.shape2.store(&mut s3, 4, value, At(0, 6343, 6359))?; }
{ let value = { let mut text = String::new(); let part = V::int(k0); rt.show(&mut text, &part, At(0, 6376, 6387))?; text.push_str(k1.text()); let part = V::int(image.shape2.field(s3.borrow(), 4, At(0, 6401, 6411))?.int()); rt.show(&mut text, &part, At(0, 6401, 6411))?; V::string(text) }; image.shape2.store(&mut s3, 0, value, At(0, 6361, 6414))?; }
{ let item = V::int(k2.borrow().count()); image.shape2.push(&mut s3, 2, item, At(0, 6416, 6448))?; }
if ((k2.borrow().count() == 0) || k1.text().is_empty()) { { let value = V::null(); image.shape2.store(&mut s3, 1, value, At(0, 6502, 6518))?; }
 }
return Ok(s3);
}

fn xsh_31_case_record_handed(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[16].clone(); let f1 = V::int(s0); let f2 = V::str(s1); let f3 = V::list(vec![V::int(s0)]); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
s3 = { let a0 = s3; let a1 = (2_i64); let prior = rt.enter_call(30, At(0, 6748, 6763)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
s3 = { let a0 = s3.clone(); let a1 = image.shape2.field(s3.borrow(), 4, At(0, 6787, 6798))?.int(); let prior = rt.enter_call(30, At(0, 6774, 6799)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
let mut s5 = s3.clone();
for mut s6 in [(1_i64), (2_i64)] { rt.poll(At(0, 6823, 6885))?; s3 = { let a0 = { let a0 = s3; let a1 = s6; let a2 = "moved"; let prior = rt.enter_call(26, At(0, 6858, 6876)); let result = xsh_26_moved(rt, image, a0, a1, a2); rt.leave_call(prior); result }?; let a1 = s6; let prior = rt.enter_call(30, At(0, 6852, 6883)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
 }
return Ok(V::list(vec![s4.clone(), s5, s3, { let a0 = s4.clone(); let a1 = (9_i64); let prior = rt.enter_call(30, At(0, 6911, 6926)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?]));
}

fn xsh_32_case_bytes(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s5 = V::list(vec![match byte_at(s1, s0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 7015, 7017))?), Some(value) => { let s3 = value; V::int(s3) } }, match byte_at(s1, rt.sub((0_i64), (1_i64), At(0, 7032, 7034))?) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 7039, 7041))?), Some(value) => { let s4 = value; V::int(s4) } }]);
if (match byte_at(s1, s0) { Some(value) => value, None => (-1_i64) } == (98_i64)) { { let item = V::int((1_i64)); rt.list_push(&mut s5, item); }
 }
if (match byte_at(s1, rt.add(s0, (1_i64), At(0, 7105, 7110))?) { Some(value) => value, None => (-1_i64) } != (44_i64)) { { let item = V::int((2_i64)); rt.list_push(&mut s5, item); }
 }
if ((match byte_at(s1, (0_i64)) { Some(value) => value, None => (-1_i64) } >= (97_i64)) && (match byte_at(s1, (0_i64)) { Some(value) => value, None => (-1_i64) } <= (98_i64))) { { let item = V::int((3_i64)); rt.list_push(&mut s5, item); }
 }
let mut s7 = rt.byte_slice(s1, (0_i64), (1_i64), At(0, 7208, 7229))?;
{ let value = V::list(vec![match ord(s7.text()) { None => V::int((0_i64)), Some(value) => { let s8 = value; V::int(s8) } }, match ord(s1) { None => V::int((0_i64)), Some(value) => { let s9 = value; V::int(s9) } }]); rt.list_extend(&mut s5, &value); }
return Ok(s5);
}

fn xsh_33_case_byte_overflow(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok(match byte_at(s1, rt.add(s0, (9223372036854775807_i64), At(0, 7354, 7377))?) { None => s0, Some(value) => { let s3 = value; s3 } });
}

fn xsh_34_case_division(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = rt.sub(rt.sub((0_i64), (9223372036854775807_i64), At(0, 7446, 7466))?, (1_i64), At(0, 7446, 7470))?;
if (s1 == "") { return Ok(rt.div(s3, rt.sub(s0, (1_i64), At(0, 7487, 7492))?, At(0, 7480, 7493))?);
 }
if (s1 == "ab") { return Ok(rt.rem(s3, s0, At(0, 7519, 7526))?);
 }
return Ok(rt.sub(rt.div(rt.add(rt.mul(s0, (7_i64), At(0, 7548, 7553))?, (3_i64), At(0, 7548, 7557))?, (2_i64), At(0, 7547, 7562))?, rt.rem(s0, rt.sub((s1.len() as i64), (8_i64), At(0, 7570, 7589))?, At(0, 7565, 7590))?, At(0, 7547, 7590))?);
}

fn xsh_35_case_regex(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<bool, Exit> {
let mut s3 = { let text = V::str(s1); rt.matches(image.constants[17].borrow(), text.text(), At(0, 7651, 7678))? };
return Ok((s3 || ((s0 > (1_i64)) && { let text = V::concat(&[s1, (rt.byte_slice("é", (0_i64), (0_i64), At(0, 7722, 7743))?).borrow().text()]); rt.matches(image.constants[18].borrow(), text.text(), At(0, 7699, 7744))? })));
}

fn xsh_36_case_numbers(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = match parse_int(({ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 7818, 7819))?; V::string(text) }).borrow().text()) { Some(value) => value, None => { return Ok(rt.sub((0_i64), (5_i64), At(0, 7848, 7850))?);
 unreachable!("a guard body that ends") } };
let mut s4 = match parse_int(s1) { Some(value) => value, None => { return Ok(s3);
 unreachable!("a guard body that ends") } };
return Ok(rt.add(s3, s4, At(0, 7914, 7927))?);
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
match present({ let a0 = s0; let a1 = s1; let prior = rt.enter_call(37, At(0, 8162, 8177)); let result = xsh_37_lookup(rt, image, a0, a1); rt.leave_call(prior); result }?) { Some(value) => { let mut s4 = value; s3 = V::concat(&[s4.text(), "."]);
 }, None => { if (s0 == (0_i64)) { s3 = { let value = image.constants[20].clone(); V::concat(&[s3.text(), value.text()]) };
 } else { s3 = { let value = V::str(s1); V::concat(&[s3.text(), value.text()]) };
 }
 } }
return Ok(s3);
}

fn xsh_39_case_from_end(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, ",");
let mut s4 = rt.from_end(s3.borrow(), 1, At(0, 8383, 8392))?.to_owned();
if (s0 < (2_i64)) { return Ok(s4);
 }
return Ok(V::concat(&[s4.text(), rt.from_end(s3.borrow(), 3, At(0, 8427, 8436))?.text()]));
}

fn xsh_40_case_decode(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let text = V::concat(&["\"", s1, (if (s0 == (2_i64)) { "" } else { "\"" })]); rt.decode(text.text(), At(0, 8505, 8564)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Ok(image.constants[21].clone());
 unreachable!("a guard body that ends") } } };
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.checks[0], At(0, 8614, 8632)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Ok(image.constants[22].clone());
 unreachable!("a guard body that ends") } } };
return Ok(s4);
}

fn xsh_41_case_decode_error(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let text = (if (s0 > (2_i64)) { { V::str(s1) } } else { { { let mut text = String::new(); text.push_str("["); let part = V::int(s0); rt.show(&mut text, &part, At(0, 8789, 8790))?; text.push_str("]"); V::string(text) } } }); rt.decode(text.text(), At(0, 8748, 8796)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 8748, 8797))) };
return Ok::<V, Exit>(match { let value = s3; rt.require(value, &image.checks[1], At(0, 8803, 8818)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 8803, 8819))) });
}

fn xsh_42_case_ranges(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s4 = { let mut items = Vec::new(); { let start = (1_i64); let end = rt.add(s0, (1_i64), At(0, 8915, 8920))?; let range = rt.range(start, end, At(0, 8906, 8921))?; for value in range { rt.poll(At(0, 8894, 8921))?; let mut s3 = value; let item = V::int(s3); items.push(item); } } V::list(items) };
{ let start = s0; let end = rt.sub(s0, (3_i64), At(0, 8946, 8951))?; let range = rt.range(start, end, At(0, 8937, 8952))?; for value in range { rt.poll(At(0, 8925, 8976))?; let mut s5 = value; { let item = V::int(rt.mul(s5, (10_i64), At(0, 8964, 8973))?); rt.list_push(&mut s4, item); }
 } }
{ let start = s0; let end = s0; let range = rt.range(start, end, At(0, 8992, 9003))?; for value in range { rt.poll(At(0, 8979, 9023))?; let mut s6 = value; { let item = V::int(s6); rt.list_push(&mut s4, item); }
 } }
{ let start = (0_i64); let end = count_chars(s1); let range = rt.range(start, end, At(0, 9038, 9066))?; for value in range { rt.poll(At(0, 9026, 9149))?; let mut s7 = value; if (s7 == (1_i64)) { continue;
 }
if (s7 > (3_i64)) { break;
 }
{ let item = V::int(rt.add(s7, (100_i64), At(0, 9134, 9144))?); rt.list_push(&mut s4, item); }
 } }
return Ok(s4);
}

fn xsh_43_case_range_ends(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (0_i64);
{ let start = rt.sub((9223372036854775807_i64), s0, At(0, 9245, 9268))?; let end = (9223372036854775807_i64); let range = rt.range(start, end, At(0, 9239, 9290))?; for value in range { rt.poll(At(0, 9227, 9330))?; let mut s4 = value; s3 = { let value = rt.sub(s4, (9223372036854775800_i64), At(0, 9302, 9328))?; rt.add(s3, value, At(0, 9293, 9328))? };
 } }
{ let start = rt.add(s3, (s1.len() as i64), At(0, 9351, 9374))?; let end = rt.sub(s3, (90_i64), At(0, 9376, 9386))?; let range = rt.range(start, end, At(0, 9345, 9387))?; for value in range { rt.poll(At(0, 9333, 9427))?; let mut s5 = value; if (s5 < s3) { break;
 }
s3 = { let value = (1_i64); rt.add(s3, value, At(0, 9415, 9425))? };
 } }
{ let start = rt.sub((0_i64), (9223372036854775807_i64), At(0, 9448, 9468))?; let end = (if (s0 > (3_i64)) { { (9223372036854775807_i64) } } else { { rt.sub((0_i64), (9223372036854775807_i64), At(0, 9510, 9533))? } }); let range = rt.range(start, end, At(0, 9442, 9536))?; for value in range { rt.poll(At(0, 9430, 9554))?; let mut s6 = value; s3 = { let value = s6; rt.add(s3, value, At(0, 9539, 9552))? };
 } }
return Ok(s3);
}

fn xsh_44_case_map_index(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = V::empty_map();
let mut s4 = V::empty_map();
{ let list = rt.split(s1, ","); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 9688, 9773))?; position += 1; let mut s5 = value; { let key = (s5.text().len() as i64); let value = V::int(s0); rt.int_map_store(&mut s3, key, value); }
{ let key = s0; let value = V::list(vec![s5.to_owned(), V::str(s1)]); rt.int_map_store(&mut s4, key, value); }
 } }
let mut s6 = rt.int_at(s4.borrow(), s0, At(0, 9786, 9795))?.to_owned();
return Ok(rt.add(rt.add(rt.add(rt.int_at(s3.borrow(), (1_i64), At(0, 9798, 9807))?.int(), s6.borrow().count(), At(0, 9798, 9819))?, count_chars(rt.list_at(rt.int_at(s4.borrow(), s0, At(0, 9822, 9831))?, (1_i64), At(0, 9822, 9834))?.text()), At(0, 9798, 9848))?, (if (s0 > (3_i64)) { { rt.int_at(s3.borrow(), s0, At(0, 9863, 9872))?.int() } } else { { (0_i64) } }), At(0, 9798, 9886))?);
}

fn xsh_45_case_join(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, ",");
let mut s5 = { let mut items = Vec::new(); { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 9982, 9999))?; position += 1; let mut s4 = value; if ((s4.text().len() as i64) > (40_i64)) { let item = s4.to_owned(); items.push(item); } } } V::list(items) };
return Ok(V::concat(&[(rt.join(s3.borrow(), image.constants[23].borrow(), At(0, 10027, 10042))?).borrow().text(), (rt.join(s3.borrow(), image.constants[24].borrow(), At(0, 10045, 10059))?).borrow().text(), (rt.join(s5.borrow(), (V::str(s1)).borrow(), At(0, 10062, 10077))?).borrow().text(), (rt.join((V::list(vec![{ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 10084, 10085))?; V::string(text) }, V::str(s1)])).borrow(), (V::str(s1)).borrow(), At(0, 10080, 10105))?).borrow().text()]));
}

fn xsh_46_case_constant_records(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[24].clone(); let f1 = V::empty_list(); let f2 = V::null(); image.shape3.record([f1, f2, f0]) };
let mut s4 = image.constants[25].clone();
{ let value = V::int(s0); image.shape3.store(&mut s4, 1, value, At(0, 10226, 10239))?; }
{ let item = V::int(s0); image.shape3.push(&mut s4, 0, item, At(0, 10241, 10255))?; }
let mut s5 = V::list(vec![image.constants[26].clone(), s4.clone(), s3.clone()]);
if text_in("a", s1) { { let item = image.constants[27].clone(); rt.list_push(&mut s5, item); }
 }
return Ok(s5);
}

fn xsh_49_case_record_field_order(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let f0 = V::int(rt.add(s0, (1_i64), At(0, 11207, 11212))?); let f1 = V::int(rt.add(rt.add(s0, (s1.len() as i64), At(0, 11220, 11239))?, (2_i64), At(0, 11220, 11243))?); image.shape4.record([f1, f0]) });
}

fn xsh_50_record_list_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
if (s0 < (0_i64)) { return Err::<V, Exit>(failure("negative item"));
 }
return Ok::<V, Exit>({ let f0 = V::str(s1); let f1 = V::bool((s0 == (0_i64))); let f2 = V::int(rt.add(s0, (1_i64), At(0, 11456, 11461))?); let f3 = V::int(rt.add(s0, (2_i64), At(0, 11469, 11474))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_51_case_record_direct_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok::<V, Exit>({ let mut items = Vec::new(); { let list = V::list(vec![V::int(s0), V::int((0_i64))]); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 11593, 11608))?; position += 1; let mut s3 = value.int(); let item = match { let a0 = s3; let a1 = s1; let prior = rt.enter_call(50, At(0, 11566, 11591)); let result = xsh_50_record_list_item(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 50, At(0, 11566, 11591))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11566, 11592))) }; items.push(item); } } V::list(items) });
}

fn xsh_52_record_mixed_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
if (s0 < (0_i64)) { return Err::<V, Exit>(failure("negative item"));
 }
return Ok::<V, Exit>({ let f0 = V::str(s1); let f1 = V::bool((s0 == (0_i64))); let f2 = V::int(rt.add(s0, (1_i64), At(0, 11755, 11760))?); let f3 = V::int(rt.add(s0, (2_i64), At(0, 11768, 11773))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_53_case_record_mixed_consumer(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let a0 = s0; let a1 = s1; let prior = rt.enter_call(52, At(0, 11938, 11964)); let result = xsh_52_record_mixed_item(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 52, At(0, 11938, 11964))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11938, 11965))) };
let mut s5 = { let mut items = Vec::new(); { let list = V::list(vec![V::int((0_i64)), V::int(s0)]); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 12008, 12023))?; position += 1; let mut s4 = value.int(); let item = match { let a0 = s4; let a1 = s1; let prior = rt.enter_call(52, At(0, 11980, 12006)); let result = xsh_52_record_mixed_item(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 52, At(0, 11980, 12006))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11980, 12007))) }; items.push(item); } } V::list(items) };
return Ok::<V, Exit>({ let f0 = V::int(image.shape5.field(s3.borrow(), 1, At(0, 12038, 12048))?.int()); let f1 = s5; image.shape6.record([f0, f1]) });
}

fn xsh_54_record_narrow(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
return Ok(s0.to_owned());
}

fn xsh_55_case_record_width(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = V::int(s0); let f1 = V::str(s1); image.shape7.record([f1, f0]) };
return Ok({ let a0 = s3.borrow(); let prior = rt.enter_call(54, At(0, 12259, 12279)); let result = xsh_54_record_narrow(rt, image, a0); rt.leave_call(prior); result }?);
}

fn xsh_56_long_list_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64, s2: &str) -> Result<V, Exit> {
if (s0 == rt.sub(s1, (1_i64), At(0, 12570, 12576))?) { return Err::<V, Exit>({ let s4 = image.constants[28].clone(); { let s5 = s1; raise("Case", "Case", "Failed", vec![("message", s4), ("code", V::int(s5))]) } });
 }
return Ok::<V, Exit>({ let f0 = V::str(s2); let f1 = V::bool((s1 == (0_i64))); let f2 = V::int(s1); let f3 = V::int(rt.add(s1, (1_i64), At(0, 12627, 12633))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_57_case_long_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(5); let item = match { let a0 = s0; let a1 = (0_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12716, 12742)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12716, 12742))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12716, 12743))) }; items.push(item); let item = match { let a0 = s0; let a1 = (1_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12745, 12771)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12745, 12771))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12745, 12772))) }; items.push(item); let item = match { let a0 = s0; let a1 = (2_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12774, 12800)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12774, 12800))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12774, 12801))) }; items.push(item); let item = match { let a0 = s0; let a1 = (3_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12809, 12835)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12809, 12835))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12809, 12836))) }; items.push(item); let item = match { let a0 = s0; let a1 = (4_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12838, 12864)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12838, 12864))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12838, 12865))) }; items.push(item); V::list(items) });
}

fn xsh_58_case_long_nested(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let mut items = Vec::with_capacity(5); let item = { let mut items = Vec::with_capacity(5); let item = V::int(s0); items.push(item); let item = V::int((0_i64)); items.push(item); let item = V::int((1_i64)); items.push(item); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((1_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); let item = V::int((4_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((4_i64)); items.push(item); let item = V::int((5_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((3_i64)); items.push(item); let item = V::int((4_i64)); items.push(item); let item = V::int((5_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((6_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::new(); { let start = (0_i64); let end = rt.rem((s1.len() as i64), (6_i64), At(0, 13163, 13182))?; let range = rt.range(start, end, At(0, 13154, 13183))?; for value in range { rt.poll(At(0, 13145, 13183))?; let mut s3 = value; let item = V::int(s3); items.push(item); } } V::list(items) }; items.push(item); V::list(items) });
}

fn xsh_59_case_long_record_snapshots(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[29].clone(); let f1 = V::int(s0); let f2 = V::str(s1); let f3 = V::list(vec![V::int(s0)]); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
s3 = { let a0 = s3; let a1 = (2_i64); let prior = rt.enter_call(30, At(0, 13332, 13347)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
let mut s5 = s3.clone();
s3 = { let a0 = s3; let a1 = (3_i64); let prior = rt.enter_call(30, At(0, 13379, 13394)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
return Ok({ let mut items = Vec::with_capacity(6); let item = s4.clone(); items.push(item); let item = s5.clone(); items.push(item); let item = s3.clone(); items.push(item); let item = { let a0 = s4.clone(); let a1 = (9_i64); let prior = rt.enter_call(30, At(0, 13421, 13437)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = { let a0 = s5.clone(); let a1 = (10_i64); let prior = rt.enter_call(30, At(0, 13439, 13456)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = { let a0 = s3.clone(); let a1 = (11_i64); let prior = rt.enter_call(30, At(0, 13458, 13474)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); V::list(items) });
}

fn xsh_60_case_list_shapes(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::empty_list();
let mut s4 = V::list(vec![V::int(s0), V::int((s1.len() as i64)), V::int((0_i64)), V::int((1_i64))]);
let mut s5 = image.constants[30].clone();
return Ok(V::list(vec![s3, s4, s5]));
}

fn xsh_61_long_word(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 13791, 13792))?; text.push_str(s1); V::string(text) });
}

fn xsh_62_case_long_checks_defaults(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let text = (if (s0 > (2_i64)) { { V::str(s1) } } else { { image.constants[33].clone() } }); rt.decode(text.text(), At(0, 14030, 14080)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 14030, 14081))) };
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.checks[2], At(0, 14098, 14116)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 14098, 14117))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(6); let item = { let a0 = (2_i64); let a1 = "default"; let prior = rt.enter_call(61, At(0, 14124, 14135)); let result = xsh_61_long_word(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = { let a0 = s0; let a1 = "default"; let prior = rt.enter_call(61, At(0, 14137, 14149)); let result = xsh_61_long_word(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = { let a0 = s0; let a1 = s1; let prior = rt.enter_call(61, At(0, 14151, 14176)); let result = xsh_61_long_word(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = match image.constants[34].borrow().text_entry("a") { Some(value) => value.to_owned(), None => image.constants[24].clone() }; items.push(item); let item = s4; items.push(item); let item = V::str(s1); items.push(item); V::list(items) });
}

fn xsh_63_case_word_ops(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = rt.sub(rt.mul(s0, (9_i64), At(0, 14279, 14284))?, (4_i64), At(0, 14279, 14288))?;
let mut s4 = rt.add((s1.len() as i64), (7_i64), At(0, 14302, 14321))?;
let mut s5 = rt.word_sar((((s3 & s4) | rt.add(s0, (1_i64), At(0, 14364, 14369))?) ^ rt.word_shr(s3, (1_i64), At(0, 14380, 14396))?), (2_i64), At(0, 14336, 14409))?;
return Ok(rt.add(rt.word_shr(rt.word_shl(s5, (3_i64), At(0, 14412, 14429))?, (1_i64), At(0, 14412, 14441))?, (rt.word_sar(rt.sub(s0, (3_i64), At(0, 14445, 14450))?, (4_i64), At(0, 14444, 14463))? & rt.sub((0_i64), (1_i64), At(0, 14473, 14475))?), At(0, 14412, 14476))?);
}

fn xsh_64_case_word_shift_count(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if (s1 == "") { { s0 } } else { { (2_i64) } });
return Ok((rt.word_shl(rt.mul(s0, (3_i64), At(0, 14583, 14588))?, s3, At(0, 14582, 14605))? ^ rt.word_shr(rt.add(s0, (1_i64), At(0, 14616, 14621))?, s3, At(0, 14615, 14638))?));
}

fn xsh_65_case_bytes_reads(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = (s1.len() as i64);
let mut s7 = V::list(vec![V::int(image.constants[35].borrow().count()), match rt.byte_at(image.constants[35].borrow(), s0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 14790, 14792))?), Some(value) => { let s4 = value; V::int(s4) } }, match rt.byte_at(image.constants[35].borrow(), rt.sub((0_i64), (1_i64), At(0, 14815, 14817))?) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 14822, 14824))?), Some(value) => { let s5 = value; V::int(s5) } }, match rt.byte_at(image.constants[35].borrow(), (40_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 14854, 14856))?), Some(value) => { let s6 = value; V::int(s6) } }]);
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), s0) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 14907, 14909))?), Some(value) => { let s8 = value; V::int(s8) } }, match rt.bytes_read_be(image.constants[35].borrow(), (4_i64), s0) { None => V::int(rt.sub((0_i64), (5_i64), At(0, 14948, 14950))?), Some(value) => { let s9 = value; V::int(s9) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (8_i64), (1_i64)) { None => V::int(rt.sub((0_i64), (6_i64), At(0, 15001, 15003))?), Some(value) => { let s10 = value; V::int(s10) } }, match rt.bytes_read_be(image.constants[35].borrow(), (8_i64), (1_i64)) { None => V::int(rt.sub((0_i64), (7_i64), At(0, 15042, 15044))?), Some(value) => { let s11 = value; V::int(s11) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (2_i64), (2_i64)) { None => V::int(rt.sub((0_i64), (8_i64), At(0, 15095, 15097))?), Some(value) => { let s12 = value; V::int(s12) } }, match rt.bytes_read_le(image.constants[35].borrow(), (3_i64), (2_i64)) { None => V::int(rt.sub((0_i64), (9_i64), At(0, 15136, 15138))?), Some(value) => { let s13 = value; V::int(s13) } }, match rt.bytes_read_le(image.constants[35].borrow(), (1_i64), (40_i64)) { None => V::int(rt.sub((0_i64), (10_i64), At(0, 15178, 15181))?), Some(value) => { let s14 = value; V::int(s14) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), rt.add(s0, s3, At(0, 15226, 15234))?) { None => V::int(rt.sub((0_i64), (11_i64), At(0, 15239, 15242))?), Some(value) => { let s15 = value; V::int(s15) } }, match rt.bytes_read_be(image.constants[35].borrow(), (2_i64), s3) { None => V::int(rt.sub((0_i64), (12_i64), At(0, 15284, 15287))?), Some(value) => { let s16 = value; V::int(s16) } }]); rt.list_extend(&mut s7, &value); }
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
{ let bytes = image.constants[35].borrow(); for byte in bytes.bytes() { rt.poll(At(0, 15655, 15753))?; let mut s6 = *byte as i64; if (s5 < s3) { s4 = { let value = rt.mul(s6, rt.add(s5, (1_i64), At(0, 15722, 15731))?, At(0, 15714, 15732))?; rt.add(s4, value, At(0, 15705, 15732))? };
 }
s5 = { let value = (1_i64); rt.add(s5, value, At(0, 15739, 15750))? };
 } }
return Ok(rt.add(s4, s5, At(0, 15756, 15769))?);
}

fn xsh_67_case_bytes_slice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.byte_slice_to_end(s1, (if (s1 == "") { { (0_i64) } } else { { (1_i64) } }), At(0, 15842, 15889))?;
let mut s4 = rt.byte_slice_to_end(s1, (s1.len() as i64), At(0, 15903, 15935))?;
let mut s5 = (if (s0 < (0_i64)) { { (0_i64) } } else { { s0 } });
let mut s6 = rt.bytes_slice(image.constants[35].borrow(), s5, Some((4_i64)), At(0, 15996, 16030))?;
let mut s7 = rt.bytes_slice(image.constants[35].borrow(), s5, Option::<i64>::None, At(0, 16048, 16079))?;
let mut s8 = (if (s0 < (0_i64)) { { (1_i64) } } else { { s0 } });
let mut s9 = rt.bytes_slice(image.constants[35].borrow(), s8, Some((2_i64)), At(0, 16134, 16162))?;
let mut s10 = rt.bytes_slice(s6.borrow(), (1_i64), Some((2_i64)), At(0, 16177, 16194))?;
return Ok({ let mut items = Vec::with_capacity(8); let item = V::int((s3.text().len() as i64)); items.push(item); let item = V::int((s4.text().len() as i64)); items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = V::int(s7.borrow().count()); items.push(item); let item = V::int(s9.borrow().count()); items.push(item); let item = V::int(s10.borrow().count()); items.push(item); let item = match rt.byte_at(s6.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 16307, 16309))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s10.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 16331, 16333))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); V::list(items) });
}

fn xsh_68_case_bytes_pack(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = (if (s1 == "") { { image.constants[36].clone() } } else { { image.constants[37].clone() } });
let mut s4 = match rt.bytes_pack_le(s0, (8_i64), At(0, 16470, 16489)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16470, 16490))) };
let mut s5 = match rt.bytes_pack_be(s0, (4_i64), At(0, 16503, 16522)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16503, 16523))) };
let mut s6 = match { let endian = s3.clone(); rt.bytes_pack_signed(s0, (8_i64), endian.text(), At(0, 16539, 16569)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16539, 16570))) };
let mut s7 = match { let endian = image.constants[37].clone(); rt.bytes_pack_signed(s0, (4_i64), endian.text(), At(0, 16590, 16620)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16590, 16621))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(10); let item = V::int(s4.borrow().count()); items.push(item); let item = V::int(s5.borrow().count()); items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = V::int(s7.borrow().count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 16702, 16704))?), Some(value) => { let s8 = value; V::int(s8) } }; items.push(item); let item = match rt.byte_at(s5.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 16724, 16726))?), Some(value) => { let s9 = value; V::int(s9) } }; items.push(item); let item = match rt.byte_at(s4.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 16753, 16755))?), Some(value) => { let s10 = value; V::int(s10) } }; items.push(item); let item = match rt.byte_at(s6.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 16778, 16780))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s7.borrow(), (3_i64)) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 16807, 16809))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); let item = match rt.bytes_read_le(s4.borrow(), (8_i64), (0_i64)) { None => V::int(rt.sub((0_i64), (5_i64), At(0, 16840, 16842))?), Some(value) => { let s13 = value; V::int(s13) } }; items.push(item); V::list(items) });
}

fn xsh_69_case_bytes_pack_errors(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match rt.bytes_pack_le(s0, (3_i64), At(0, 16926, 16945)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[38].clone() } };
let mut s4 = match rt.bytes_pack_be(s0, (4_i64), At(0, 16972, 16991)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[39].clone() } };
let mut s5 = (if (s1 == "") { { image.constants[40].clone() } } else { { V::str(s1) } });
let mut s6 = match { let endian = s5.clone(); rt.bytes_pack_signed(s0, (4_i64), endian.text(), At(0, 17077, 17107)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[41].clone() } };
return Ok({ let mut items = Vec::with_capacity(6); let item = V::int(s3.borrow().count()); items.push(item); let item = V::int(s4.borrow().count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 17171, 17173))?), Some(value) => { let s7 = value; V::int(s7) } }; items.push(item); let item = match rt.byte_at(s4.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 17196, 17198))?), Some(value) => { let s8 = value; V::int(s8) } }; items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = match rt.byte_at(s6.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 17235, 17237))?), Some(value) => { let s9 = value; V::int(s9) } }; items.push(item); V::list(items) });
}

fn xsh_70_error_make(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok(error_value("Case", "Case", "Failed", vec![("message", V::str(s1)), ("code", V::int(s0))]));
}

fn xsh_71_case_error_raised(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Err::<i64, Exit>({ let error = { let a0 = rt.add(s0, (1_i64), At(0, 17400, 17405))?; let a1 = s1; let prior = rt.enter_call(70, At(0, 17389, 17412)); let result = xsh_70_error_make(rt, image, a0, a1); rt.leave_call(prior); result }?; raise_value(error) });
}

fn xsh_72_case_error_branch(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
if (s0 < (0_i64)) { return Err::<i64, Exit>({ let s3 = V::str(s1); { let s4 = s0; raise("Case", "Case", "Failed", vec![("message", s3), ("code", V::int(s4))]) } });
 } else { return Ok::<i64, Exit>(rt.mul(s0, (2_i64), At(0, 17542, 17547))?);
 }
unreachable!("a body without a value")
}

fn xsh_73_case_error_fallback(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = match { let a0 = s0; let a1 = s1; let prior = rt.enter_call(71, At(0, 17621, 17647)); let result = xsh_71_case_error_raised(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 71, At(0, 17621, 17647))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; rt.sub((0_i64), (7_i64), At(0, 17651, 17653))? } };
let mut s4 = match { let a0 = s0; let a1 = s1; let prior = rt.enter_call(72, At(0, 17669, 17695)); let result = xsh_72_case_error_branch(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 72, At(0, 17669, 17695))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; rt.sub((0_i64), (9_i64), At(0, 17699, 17701))? } };
return Ok(rt.add(s3, s4, At(0, 17704, 17718))?);
}

fn xsh_74_case_discard_comp(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let mut items = Vec::new(); { let start = (0_i64); let end = (6_i64); let range = rt.range(start, end, At(0, 17811, 17819))?; for _ in range { rt.poll(At(0, 17802, 17819))?; let item = V::int(s0); items.push(item); } } V::list(items) };
let mut s4 = { let mut items = Vec::new(); { let bytes = image.constants[35].borrow(); for _ in bytes.bytes() { rt.poll(At(0, 17856, 17877))?; let item = V::int((s1.len() as i64)); items.push(item); } } V::list(items) };
let mut s6 = { let mut items = Vec::new(); { let start = (0_i64); let end = (10_i64); let range = rt.range(start, end, At(0, 17916, 17925))?; for value in range { rt.poll(At(0, 17903, 17925))?; let mut s5 = value; if (rt.rem(s5, (2_i64), At(0, 17929, 17938))? == (1_i64)) { let item = V::int(s5); items.push(item); } } } V::list(items) };
let mut s8 = { let mut items = Vec::new(); { let list = image.constants[42].borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 17966, 17988))?; position += 1; let mut s7 = value.int(); let item = V::int(s7); items.push(item); } } V::list(items) };
return Ok(V::list(vec![s3, s4, s6, s8]));
}

fn xsh_75_case_bytes_module(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::bytes(s1.as_bytes());
let mut s4 = rt.bytes_concat((V::list(vec![s3.clone(), image.constants[43].clone(), V::bytes("xy".as_bytes())])).borrow(), At(0, 18151, 18205))?;
let mut s5 = match rt.bytes_zero(rt.add(s0, (2_i64), At(0, 18231, 18236))?, At(0, 18220, 18237)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 18220, 18238))) };
let mut s6 = match rt.bytes_from_ints((V::list(vec![V::int((65_i64)), V::int((66_i64)), V::int(s0), V::int((255_i64))])).borrow(), At(0, 18252, 18285)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 18252, 18286))) };
let mut s8 = match rt.bytes_with(s4.borrow(), (1_i64), image.constants[44].borrow(), At(0, 18303, 18337)) { None => image.constants[38].clone(), Some(value) => { let s7 = value; s7.clone() } };
let mut s10 = match rt.bytes_with(s4.borrow(), (100_i64), image.constants[44].borrow(), At(0, 18364, 18400)) { None => image.constants[45].clone(), Some(value) => { let s9 = value; s9.clone() } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(10); let item = V::int(s3.borrow().count()); items.push(item); let item = V::int(s4.borrow().count()); items.push(item); let item = V::int(s5.borrow().count()); items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = V::int(s8.borrow().count()); items.push(item); let item = V::int(s10.borrow().count()); items.push(item); let item = match rt.byte_at(s8.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 18531, 18533))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s8.borrow(), (1_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 18557, 18559))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); let item = match rt.byte_at(s8.borrow(), (2_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 18583, 18585))?), Some(value) => { let s13 = value; V::int(s13) } }; items.push(item); let item = match rt.byte_at(s6.borrow(), (2_i64)) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 18606, 18608))?), Some(value) => { let s14 = value; V::int(s14) } }; items.push(item); V::list(items) });
}

fn xsh_76_case_bytes_module_errors(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match rt.bytes_zero(rt.sub(s0, (s1.len() as i64), At(0, 18711, 18730))?, At(0, 18700, 18731)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[46].clone() } };
let mut s4 = match rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((256_i64))])).borrow(), At(0, 18756, 18781)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[47].clone() } };
let mut s5 = match rt.bytes_from_ints((V::list(vec![V::int(s0), V::int(rt.sub((0_i64), (1_i64), At(0, 18831, 18833))?)])).borrow(), At(0, 18811, 18835)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[48].clone() } };
let mut s6 = rt.bytes_concat((V::empty_list()).borrow(), At(0, 18865, 18881))?;
return Ok(V::list(vec![V::int(s3.borrow().count()), V::int(s4.borrow().count()), V::int(s5.borrow().count()), V::int(s6.borrow().count())]));
}

fn xsh_77_case_record_spread(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[49].clone(); let f1 = V::int((1_i64)); let f2 = V::str(s1); let f3 = V::empty_list(); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = { let base = s3.clone(); let f0 = V::int(s0); let f1 = V::list(vec![V::int(s0)]); image.shape2.record([image.shape2.field(base.borrow(), 0, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 1, At(0, 0, 0))?.to_owned(), f1, image.shape2.field(base.borrow(), 3, At(0, 0, 0))?.to_owned(), f0]) };
let mut s5 = { let base = s4.clone(); let f0 = V::concat(&[s1, "!"]); image.shape2.record([f0, image.shape2.field(base.borrow(), 1, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 2, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 3, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 4, At(0, 0, 0))?.to_owned()]) };
let mut s6 = { let base = s3.clone(); let f0 = V::int((7_i64)); let f1 = V::int(rt.add(s0, (2_i64), At(0, 19201, 19206))?); image.shape2.record([image.shape2.field(base.borrow(), 0, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 1, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 2, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 3, At(0, 0, 0))?.to_owned(), f1]) };
return Ok(V::list(vec![s3, s4, s5, s6]));
}

fn xsh_78_case_const_spread(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let base = image.constants[50].clone(); let f0 = V::str(s1); image.shape3.record([image.shape3.field(base.borrow(), 0, At(0, 0, 0))?.to_owned(), image.shape3.field(base.borrow(), 1, At(0, 0, 0))?.to_owned(), f0]) };
let mut s4 = { let base = s3.clone(); let f0 = V::int(s0); image.shape3.record([image.shape3.field(base.borrow(), 0, At(0, 0, 0))?.to_owned(), f0, image.shape3.field(base.borrow(), 2, At(0, 0, 0))?.to_owned()]) };
return Ok(V::list(vec![s3, s4]));
}

fn xsh_79_case_list_slice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = (if (s0 < (0_i64)) { { image.constants[51].clone() } } else { { image.constants[52].clone() } });
let mut s4 = rt.slice_value(s3.borrow(), Some((1_i64)), Option::<i64>::None, At(0, 19632, 19642))?;
let mut s5 = rt.slice_value(s3.borrow(), Option::<i64>::None, Some((2_i64)), At(0, 19658, 19668))?;
let mut s6 = rt.slice_value(s3.borrow(), Some((1_i64)), Some((3_i64)), At(0, 19681, 19692))?;
let mut s7 = rt.slice_value(s3.borrow(), Some(rt.sub((0_i64), (2_i64), At(0, 19711, 19713))?), Option::<i64>::None, At(0, 19705, 19716))?;
let mut s8 = rt.slice_value((V::str(s1)).borrow(), Some((1_i64)), Option::<i64>::None, At(0, 19730, 19739))?;
let mut s9 = rt.slice_value(image.constants[52].borrow(), Some(s0), Some(rt.add(s0, (2_i64), At(0, 19770, 19775))?), At(0, 19754, 19776))?;
return Ok({ let mut items = Vec::with_capacity(10); let item = V::int(s4.borrow().count()); items.push(item); let item = V::int(s5.borrow().count()); items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = V::int(s7.borrow().count()); items.push(item); let item = V::int((s8.text().len() as i64)); items.push(item); let item = V::int(s9.borrow().count()); items.push(item); let item = V::int(rt.list_at(s4.borrow(), (0_i64), At(0, 19862, 19873))?.int()); items.push(item); let item = V::int(rt.list_at(s6.borrow(), (0_i64), At(0, 19875, 19881))?.int()); items.push(item); let item = V::int(rt.list_at(s7.borrow(), (0_i64), At(0, 19883, 19889))?.int()); items.push(item); let item = V::int(rt.list_at(s9.borrow(), (0_i64), At(0, 19891, 19899))?.int()); items.push(item); V::list(items) });
}

fn xsh_80_case_const_tags(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = (if (s0 > (0_i64)) { { image.constants[53].clone() } } else { { rt.list_at(image.constants[54].borrow(), rt.rem((s1.len() as i64), (2_i64), At(0, 20024, 20043))?, At(0, 20012, 20044))?.to_owned() } });
let mut s4 = (if same(s3.borrow(), image.constants[55].borrow()) { { image.constants[11].clone() } } else { { image.constants[56].clone() } });
return Ok(V::list(vec![{ let a0 = image.constants[57].borrow(); let prior = rt.enter_call(27, At(0, 20115, 20137)); let result = xsh_27_size_name(rt, image, a0); rt.leave_call(prior); result }?, { let a0 = s3.borrow(); let prior = rt.enter_call(27, At(0, 20139, 20156)); let result = xsh_27_size_name(rt, image, a0); rt.leave_call(prior); result }?, s4]));
}

fn xsh_81_byte_shift(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64) -> Result<i64, Exit> {
return Ok((rt.word_shr(s0, rt.mul(s1, (8_i64), At(0, 20233, 20242))?, At(0, 20218, 20243))? & (255_i64)));
}

fn xsh_82_byte_width(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
if (s0 < (0_i64)) { return Ok((1_i64));
 } else { return Ok((2_i64));
 }
unreachable!("a body without a value")
}

fn xsh_83_case_bytes_computed(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s4 = match { let a0 = { let mut items = Vec::new(); { let start = (0_i64); let end = (4_i64); let range = rt.range(start, end, At(0, 20552, 20560))?; for value in range { rt.poll(At(0, 20539, 20560))?; let mut s3 = value; let item = V::int({ let a0 = s0; let a1 = s3; let prior = rt.enter_call(81, At(0, 20518, 20538)); let result = xsh_81_byte_shift(rt, image, a0, a1); rt.leave_call(prior); result }?); items.push(item); } } V::list(items) }; rt.bytes_from_ints(a0.borrow(), At(0, 20501, 20562)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[58].clone() } };
let mut s6 = { let a0 = { let mut items = Vec::new(); { let start = (0_i64); let end = (2_i64); let range = rt.range(start, end, At(0, 20648, 20656))?; for value in range { rt.poll(At(0, 20635, 20656))?; let mut s5 = value; let item = match rt.bytes_pack_le(rt.add(s0, s5, At(0, 20613, 20622))?, (2_i64), At(0, 20599, 20626)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[59].clone() } }; items.push(item); } } V::list(items) }; rt.bytes_concat(a0.borrow(), At(0, 20585, 20658))? };
let mut s7 = match { let a0 = { let left = { let a0 = s0; let prior = rt.enter_call(82, At(0, 20685, 20698)); let result = xsh_82_byte_width(rt, image, a0); rt.leave_call(prior); result }?; let right = (1_i64); rt.add(left, right, At(0, 20685, 20702))? }; rt.bytes_zero(a0, At(0, 20674, 20703)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 20674, 20704))) };
let mut s9 = match { let a0 = s6.clone(); let a1 = { let left = { let a0 = s0; let prior = rt.enter_call(82, At(0, 20746, 20759)); let result = xsh_82_byte_width(rt, image, a0); rt.leave_call(prior); result }?; let right = (1_i64); rt.sub(left, right, At(0, 20746, 20763))? }; let a2 = match rt.bytes_pack_le((1_i64), (1_i64), At(0, 20765, 20784)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[58].clone() } }; rt.bytes_with(a0.borrow(), a1, a2.borrow(), At(0, 20721, 20792)) } { None => image.constants[58].clone(), Some(value) => { let s8 = value; s8.clone() } };
let mut s11 = match { let a0 = s6.clone(); let a1 = { let a0 = s0; let prior = rt.enter_call(82, At(0, 20835, 20848)); let result = xsh_82_byte_width(rt, image, a0); rt.leave_call(prior); result }?; let a2 = { let a0 = s0; let prior = rt.enter_call(82, At(0, 20850, 20863)); let result = xsh_82_byte_width(rt, image, a0); rt.leave_call(prior); result }?; rt.bytes_read_le(a0.borrow(), a1, a2) } { None => rt.sub((0_i64), (1_i64), At(0, 20868, 20870))?, Some(value) => { let s10 = value; s10 } };
let mut s12 = (if (s1 == "") { { image.constants[36].clone() } } else { { image.constants[37].clone() } });
let mut s13 = match { let a0 = s0; let a1 = { let a0 = s0; let prior = rt.enter_call(82, At(0, 20963, 20976)); let result = xsh_82_byte_width(rt, image, a0); rt.leave_call(prior); result }?; let a2 = s12.clone(); rt.bytes_pack_signed(a0, a1, a2.text(), At(0, 20942, 20984)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[58].clone() } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(8); let item = V::int(s4.borrow().count()); items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = V::int(s7.borrow().count()); items.push(item); let item = V::int(s9.borrow().count()); items.push(item); let item = V::int(s11); items.push(item); let item = V::int(s13.borrow().count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 21096, 21098))?), Some(value) => { let s14 = value; V::int(s14) } }; items.push(item); let item = match rt.byte_at(s9.borrow(), (1_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 21122, 21124))?), Some(value) => { let s15 = value; V::int(s15) } }; items.push(item); V::list(items) });
}

fn xsh_84_case_result_patterns(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s4 = { let subject = rt.parse_int_result(s1, At(0, 21334, 21350)); match subject.borrow().result_ok(false) { Some(value) => { let mut s3 = value.borrow().int(); { s3 } }, None => { { rt.sub((0_i64), (1_i64), At(0, 21368, 21370))? } } } };
let mut s6 = { let subject = { let result = { let endian = image.constants[36].clone(); rt.bytes_pack_signed(s0, (2_i64), endian.text(), At(0, 21406, 21439)) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s5 = value; { s5.borrow().count() } }, None => { { rt.sub((0_i64), (7_i64), At(0, 21462, 21464))? } } } };
let mut s7 = rt.sub((0_i64), (8_i64), At(0, 21483, 21485))?;
{ let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((300_i64))])).borrow(), At(0, 21506, 21531)); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s8 = value; s7 = s8.borrow().count();
 }, None => {  } } }
let mut s10 = { let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(rt.add(s0, (1_i64), At(0, 21613, 21618))?), V::int((2_i64))])).borrow(), At(0, 21596, 21623)); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s9 = value; { s9.borrow().count() } }, None => { { rt.sub((0_i64), (9_i64), At(0, 21646, 21648))? } } } };
let mut s13 = match present(match rt.bytes_with(image.constants[60].borrow(), (1_i64), image.constants[61].borrow(), At(0, 21665, 21700)) { None => V::null(), Some(value) => { let s11 = value; V::optional(rt.byte_at(s11.borrow(), (1_i64))) } }) { None => rt.sub((0_i64), (10_i64), At(0, 21716, 21719))?, Some(value) => { let s12 = value.borrow().int(); s12 } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(5); let item = V::int(s4); items.push(item); let item = V::int(s6); items.push(item); let item = V::int(s7); items.push(item); let item = V::int(s10); items.push(item); let item = V::int(s13); items.push(item); V::list(items) });
}

fn xsh_85_case_result_propagate(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return { let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((200_i64))])).borrow(), At(0, 21855, 21880)); rt.settle(result)? }; if let Some(value) = subject.borrow().result_ok(false) { let mut s3 = value; { Ok::<V, Exit>(V::list(vec![V::int(s3.borrow().count()), V::int((s1.len() as i64))])) } } else if let Some(value) = subject.borrow().result_err(false) { let mut s4 = value; { Err::<V, Exit>({ let error = s4; raise_value(error) }) } } else { unreachable!("a match that names every variant") } };
}

fn xsh_86_case_result_statements(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s5 = { let subject = { let result = { let endian = image.constants[36].clone(); rt.bytes_pack_signed(s0, (2_i64), endian.text(), At(0, 22067, 22100)) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s3 = value; { V::list(vec![V::int(s3.borrow().count()), match rt.byte_at(s3.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 22135, 22137))?), Some(value) => { let s4 = value; V::int(s4) } }]) } }, None => { { V::list(vec![V::int(rt.sub((0_i64), (1_i64), At(0, 22149, 22151))?)]) } } } };
{ let subject = rt.parse_int_result(s1, At(0, 22176, 22192)); match subject.borrow().result_ok(false) { Some(value) => { let mut s6 = value.borrow().int(); { let item = V::int(rt.mul(s6, (2_i64), At(0, 22207, 22216))?); rt.list_push(&mut s5, item); }
 }, None => { { let item = V::int(rt.sub((0_i64), (2_i64), At(0, 22241, 22243))?); rt.list_push(&mut s5, item); }
 } } }
{ let subject = V::int(s0); if same(subject.borrow(), (V::int((0_i64))).borrow()) { { let item = V::int((100_i64)); rt.list_push(&mut s5, item); }
 } else if same(subject.borrow(), (V::int((1_i64))).borrow()) { { let item = V::int((200_i64)); rt.list_push(&mut s5, item); }
 } else { { let item = V::int(rt.add((300_i64), s0, At(0, 22325, 22332))?); rt.list_push(&mut s5, item); }
 } }
return Ok(s5);
}

fn xsh_87_case_for_enumerate(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s4 = { let mut items = Vec::new(); { let start = (0_i64); let end = (4_i64); let range = rt.range(start, end, At(0, 22492, 22500))?; for value in range { rt.poll(At(0, 22479, 22500))?; let mut s3 = value; let item = { let f0 = V::str(s1); let f1 = V::int(rt.add(s0, s3, At(0, 22468, 22477))?); image.shape8.record([f1, f0]) }; items.push(item); } } V::list(items) };
let mut s5 = V::list(vec![V::int(s0)]);
{ let list = s4.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 22520, 22598))?; let mut s6 = position; position += 1; let mut s7 = value.to_owned(); { let item = V::int(rt.add(rt.mul(s6, image.shape8.field(s7.borrow(), 0, At(0, 22565, 22571))?.int(), At(0, 22557, 22571))?, (image.shape8.field(s7.borrow(), 1, At(0, 22574, 22582))?.text().len() as i64), At(0, 22557, 22593))?); rt.list_push(&mut s5, item); }
 } }
{ let list = image.constants[62].borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 22601, 22675))?; let mut s8 = position; position += 1; let mut s9 = value.to_owned(); { let item = V::int(rt.add(s8, (s9.text().len() as i64), At(0, 22647, 22670))?); rt.list_push(&mut s5, item); }
 } }
return Ok(s5);
}

fn xsh_88_case_for_enumerate_break(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (s1.len() as i64);
{ let list = V::list(vec![V::int(s0), V::int(rt.add(s0, (1_i64), At(0, 22799, 22804))?), V::int(rt.add(s0, (2_i64), At(0, 22806, 22811))?), V::int(rt.add(s0, (3_i64), At(0, 22813, 22818))?)]); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 22775, 22881))?; let mut s4 = position; position += 1; let mut s5 = value.int(); if (s4 == (2_i64)) { continue;
 }
s3 = { let value = rt.mul(s4, s5, At(0, 22864, 22877))?; rt.add(s3, value, At(0, 22855, 22878))? };
 } }
{ let list = image.constants[63].borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 22884, 22975))?; let mut s6 = position; position += 1; let mut s7 = value.int(); if (s6 == (1_i64)) { break;
 }
s3 = { let value = rt.add(s6, s7, At(0, 22958, 22971))?; rt.add(s3, value, At(0, 22949, 22972))? };
 } }
return Ok(s3);
}

fn xsh_89_case_for_map(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::list(vec![V::int(s0), V::int((s1.len() as i64))]);
{ let entries = rt.map_entries(image.constants[64].borrow()); for (key, value) in entries { rt.poll(At(0, 23074, 23158))?; let mut s4 = key; let mut s5 = value.borrow().int(); { let item = V::int(rt.add(rt.add(rt.mul((s4.text().len() as i64), (100_i64), At(0, 23121, 23141))?, s5, At(0, 23121, 23149))?, s0, At(0, 23121, 23153))?); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[65].borrow()); for (key, value) in entries { rt.poll(At(0, 23161, 23244))?; let mut s6 = key; let mut s7 = value.borrow().int(); { let item = V::int(rt.add(rt.mul(s7, (1000_i64), At(0, 23210, 23222))?, (s6.text().len() as i64), At(0, 23210, 23239))?); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[66].borrow()); for (key, value) in entries { rt.poll(At(0, 23247, 23316))?; let mut s8 = key;  { let item = V::int((s8.text().len() as i64)); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[67].borrow()); for (key, value) in entries { rt.poll(At(0, 23319, 23381))?;  let mut s9 = value.borrow().int(); { let item = V::int(s9); rt.list_push(&mut s3, item); }
 } }
return Ok(s3);
}

fn xsh_90_case_method_results(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = image.constants[68].clone();
let mut s4 = V::empty_list();
let mut s5 = image.constants[69].clone();
{ let item = (if rt.bytes_starts_with(s5.borrow(), image.constants[70].borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s4, item); }
{ let item = (if rt.bytes_starts_with(s5.borrow(), image.constants[71].borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s4, item); }
{ let item = (if rt.bytes_ends_with(s5.borrow(), image.constants[71].borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s4, item); }
{ let item = match rt.bytes_find(s5.borrow(), image.constants[72].borrow(), 0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 23797, 23799))?), Some(value) => { let s6 = value; V::int(s6) } }; rt.list_push(&mut s4, item); }
{ let item = match rt.bytes_find(s5.borrow(), image.constants[72].borrow(), (3_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 23841, 23843))?), Some(value) => { let s10 = value; V::int(s10) } }; rt.list_push(&mut s4, item); }
{ let item = match rt.bytes_find(s5.borrow(), image.constants[73].borrow(), 0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 23875, 23877))?), Some(value) => { let s11 = value; V::int(s11) } }; rt.list_push(&mut s4, item); }
{ let item = match rt.bytes_find(s5.borrow(), (V::bytes(s1.as_bytes())).borrow(), s0) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 23935, 23937))?), Some(value) => { let s15 = value; V::int(s15) } }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = rt.list_get(s3.borrow(), s0); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s16 = value.borrow().int(); { V::int(s16) } }, None => { { V::int(rt.sub((0_i64), (1_i64), At(0, 23998, 24000))?) } } } }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = rt.list_get(s3.borrow(), (2_i64)); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s17 = value.borrow().int(); { V::int(s17) } }, None => { { V::int(rt.sub((0_i64), (1_i64), At(0, 24063, 24065))?) } } } }; rt.list_push(&mut s4, item); }
{ let subject = { let result = rt.list_get(s3.borrow(), rt.add(s0, (1_i64), At(0, 24100, 24105))?); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s18 = value.borrow().int(); { let item = V::int(s18); rt.list_push(&mut s4, item); }
 }, None => {  } } }
let mut s19 = match rt.list_get(s3.borrow(), (1_i64)).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 24141, 24154))) };
{ let item = V::int(s19); rt.list_push(&mut s4, item); }
let mut s20 = V::empty_map();
{ let key = (1_i64); let value = V::int((7_i64)); rt.int_map_store(&mut s20, key, value); }
{ let key = (2_i64); let value = V::int(s0); rt.int_map_store(&mut s20, key, value); }
{ let item = match image.constants[74].borrow().text_entry("a") { Some(value) => value.to_owned(), None => V::int(rt.sub((0_i64), (3_i64), At(0, 24273, 24275))?) }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = rt.text_map_get(image.constants[75].borrow(), "zz"); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s21 = value.borrow().int(); { V::int(s21) } }, None => { { V::int(rt.sub((0_i64), (4_i64), At(0, 24346, 24348))?) } } } }; rt.list_push(&mut s4, item); }
{ let item = match rt.int_map_get(s20.borrow(), (2_i64)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 24362, 24376))) }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = rt.int_map_get(s20.borrow(), (9_i64)); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s22 = value.borrow().int(); { V::int(s22) } }, None => { { V::int(rt.sub((0_i64), (5_i64), At(0, 24438, 24440))?) } } } }; rt.list_push(&mut s4, item); }
{ let item = V::int(((match rt.text_map_get(image.constants[76].borrow(), "ab") { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 24454, 24469))) }).borrow().text().len() as i64)); rt.list_push(&mut s4, item); }
{ let item = match rt.text_find(s1, "a", s0) { None => V::int(rt.sub((0_i64), (6_i64), At(0, 24521, 24523))?), Some(value) => { let s26 = value; V::int(s26) } }; rt.list_push(&mut s4, item); }
{ let item = match rt.text_find(s1, "a", (2_i64)) { None => V::int(rt.sub((0_i64), (6_i64), At(0, 24563, 24565))?), Some(value) => { let s30 = value; V::int(s30) } }; rt.list_push(&mut s4, item); }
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
    Native { index: 79, name: "case_list_slice", depth: 1, fallible: false, run: |rt, image, args| xsh_79_case_list_slice(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 80, name: "case_const_tags", depth: 2, fallible: false, run: |rt, image, args| xsh_80_case_const_tags(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 81, name: "byte_shift", depth: 1, fallible: false, run: |rt, image, args| xsh_81_byte_shift(rt, image, args.at(0).int(), args.at(1).int()).map(V::int) },
    Native { index: 82, name: "byte_width", depth: 1, fallible: false, run: |rt, image, args| xsh_82_byte_width(rt, image, args.at(0).int()).map(V::int) },
    Native { index: 83, name: "case_bytes_computed", depth: 2, fallible: true, run: |rt, image, args| xsh_83_case_bytes_computed(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 84, name: "case_result_patterns", depth: 1, fallible: true, run: |rt, image, args| xsh_84_case_result_patterns(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 85, name: "case_result_propagate", depth: 1, fallible: true, run: |rt, image, args| xsh_85_case_result_propagate(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 86, name: "case_result_statements", depth: 1, fallible: false, run: |rt, image, args| xsh_86_case_result_statements(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 87, name: "case_for_enumerate", depth: 1, fallible: false, run: |rt, image, args| xsh_87_case_for_enumerate(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 88, name: "case_for_enumerate_break", depth: 1, fallible: false, run: |rt, image, args| xsh_88_case_for_enumerate_break(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 89, name: "case_for_map", depth: 1, fallible: false, run: |rt, image, args| xsh_89_case_for_map(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 90, name: "case_method_results", depth: 1, fallible: true, run: |rt, image, args| xsh_90_case_method_results(rt, image, args.at(0).int(), args.at(1).text()) },
];
