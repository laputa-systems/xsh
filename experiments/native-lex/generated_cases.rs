use xsh::native_lex::{
    At, Exit, Native, R, Requirement, Runtime, Shape, V, byte_at, count_chars, failure, find,
    ord, parse_int, present, raise, same, text_in, unwrap,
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
        let mut constants = Vec::with_capacity(40);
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
        constants.push(V::str("le"));
        constants.push(V::str("be"));
        constants.push(V::bytes(&[110, 111, 110, 101]));
        constants.push(V::bytes(&[102, 97, 108, 108, 98, 97, 99, 107]));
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
            constants,
            checks,
        })
    }
}

fn xsh_0_case_copies(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, "");
let mut s4 = V::empty_list();
let mut s5 = (0_i64);
while (s5 < s3.borrow().count()) { rt.poll_while(At(0, 579, 640))?; { let item = V::int(s5); rt.list_push(&mut s4, item); }
s5 = { let value = (1_i64); rt.add(s5, value, At(0, 627, 638))? };
 }
if (s0 == (1_i64)) { { let key = rt.add(s5, (1_i64), At(0, 661, 671))?; let value = V::int(rt.add((9223372036854775807_i64), s5, At(0, 675, 703))?); rt.list_store(&mut s4, key, value, At(0, 655, 703))?; }
 }
if (s0 == (2_i64)) { { let key = rt.add((9223372036854775807_i64), s5, At(0, 726, 754))?; let value = V::int(rt.list_at(s4.borrow(), rt.add(s5, (1_i64), At(0, 764, 774))?, At(0, 758, 775))?.int()); rt.list_store(&mut s4, key, value, At(0, 720, 775))?; }
 }
if (s0 == (3_i64)) { s5 = rt.sub(rt.list_at(s4.borrow(), rt.add(s5, (1_i64), At(0, 807, 817))?, At(0, 801, 818))?.int(), rt.list_at(s4.borrow(), rt.add(s5, (2_i64), At(0, 827, 837))?, At(0, 821, 838))?.int(), At(0, 801, 838))?;
 }
let mut s6 = s4.clone();
{ let key = (0_i64); let value = V::int((100_i64)); rt.list_store(&mut s4, key, value, At(0, 864, 879))?; }
{ let item = V::int((200_i64)); rt.list_push(&mut s4, item); }
let mut s7 = V::empty_map();
{ let key = (1_i64); let value = V::int((1_i64)); rt.int_map_store(&mut s7, key, value); }
let mut s8 = s7.clone();
{ let key = (1_i64); let value = V::int((2_i64)); rt.int_map_store(&mut s7, key, value); }
{ let key = (2_i64); let value = V::int((3_i64)); rt.int_map_store(&mut s7, key, value); }
let mut s9 = (0_i64);
{ let list = s4.clone(); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 1015, 1067))?; position += 1; let mut s10 = value.int(); { let key = (1_i64); let value = V::int(s10); rt.list_store(&mut s4, key, value, At(0, 1035, 1051))?; }
s9 = { let value = s10; rt.add(s9, value, At(0, 1052, 1065))? };
 } }
return Ok({ let f0 = s6; let f1 = s4; let f2 = s8; let f3 = s7; let f4 = V::int(s9); image.shape0.record([f1, f0, f3, f2, f4]) });
}

fn xsh_1_checked(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
if (s0 < (2_i64)) { return Err::<i64, Exit>({ let s2 = image.constants[0].clone(); { let s3 = s0; raise("Case", "Case", "Failed", vec![("message", s2), ("code", V::int(s3))]) } });
 }
return Ok::<i64, Exit>(s0);
}

fn xsh_2_case_kept_result(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let result = { let a0 = s0; let prior = rt.enter_call(1, At(0, 1415, 1425)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1415, 1425))) }.map(V::int); rt.settle(result)? };
let mut s4 = match { let a0 = (s1.len() as i64); let prior = rt.enter_call(1, At(0, 1440, 1464)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1440, 1464))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 1440, 1465))) };
if (s0 == (7_i64)) { return unwrap(s3).map(|value| value.borrow().int());
 }
return Ok::<i64, Exit>(s4);
}

fn xsh_3_case_result_items(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = V::empty_list();
{ let item = { let result = { let a0 = s0; let prior = rt.enter_call(1, At(0, 1595, 1605)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1595, 1605))) }.map(V::int); rt.settle(result)? }; rt.list_push(&mut s3, item); }
{ let item = { let result = { let a0 = (s1.len() as i64); let prior = rt.enter_call(1, At(0, 1619, 1643)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1619, 1643))) }.map(V::int); rt.settle(result)? }; rt.list_push(&mut s3, item); }
return Ok::<i64, Exit>(rt.add(s3.borrow().count(), match unwrap(rt.list_at(s3.borrow(), (0_i64), At(0, 1665, 1673))?.to_owned()).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (40_i64) } }, At(0, 1650, 1680))?);
}

fn xsh_4_case_result_choice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if (s1 == "") { { { let result = { let a0 = s0; let prior = rt.enter_call(1, At(0, 1776, 1786)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1776, 1786))) }.map(V::int); rt.settle(result)? } } } else { { { let result = { let a0 = (3_i64); let prior = rt.enter_call(1, At(0, 1796, 1806)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1796, 1806))) }.map(V::int); rt.settle(result)? } } });
return Ok::<i64, Exit>(rt.add(match unwrap(s3).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (100_i64) } }, (1_i64), At(0, 1814, 1833))?);
}

fn xsh_5_case_result_record(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let f0 = { let result = { let a0 = s0; let prior = rt.enter_call(1, At(0, 1901, 1911)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1901, 1911))) }.map(V::int); rt.settle(result)? }; let f1 = V::int((s1.len() as i64)); image.shape1.record([f0, f1]) });
}

fn xsh_6_case_unsigned_let(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let value = rt.sub(s0, (2_i64), At(0, 2011, 2016))?; rt.unsigned(value, "value", "UInt", At(0, 1994, 2017))? };
return Ok(rt.add(s3, (s1.len() as i64), At(0, 2019, 2041))?);
}

fn xsh_7_case_unsigned_assign(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let value = (s1.len() as i64); rt.unsigned(value, "value", "UInt", At(0, 2101, 2134))? };
s3 = { let value = s0; rt.unsigned(value, "assignment", "UInt", At(0, 2136, 2145))? };
s3 = { let value = { let value = (1_i64); rt.sub(s3, value, At(0, 2147, 2157))? }; rt.unsigned(value, "assignment", "UInt", At(0, 2147, 2157))? };
return Ok(s3);
}

fn xsh_8_case_parts(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok(rt.add((rt.split(s1, "")).borrow().count(), rt.mul((rt.split(s1, ",")).borrow().count(), s0, At(0, 2236, 2261))?, At(0, 2213, 2261))?);
}

fn xsh_9_case_call_order(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(1, At(0, 2413, 2423)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 2413, 2423))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2413, 2424))) }; let right = match { let a0 = rt.sub((s1.len() as i64), (1_i64), At(0, 2435, 2454))?; let prior = rt.enter_call(1, At(0, 2427, 2455)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 2427, 2455))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2427, 2456))) }; rt.add(left, right, At(0, 2413, 2456))? });
}

fn xsh_10_case_written_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::list(vec![V::int(s0), V::int((2_i64))]);
{ let list = s3.clone(); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 2611, 2694))?; position += 1; let mut s4 = value.int(); { let item = V::int(rt.add(s4, (s1.len() as i64), At(0, 2648, 2671))?); rt.list_push(&mut s3, item); }
{ let key = (0_i64); let value = V::int((9_i64)); rt.list_store(&mut s3, key, value, At(0, 2677, 2691))?; }
 } }
return Ok(s3);
}

fn xsh_11_case_kept_items(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::list(vec![rt.split(s1, ","), V::list(vec![V::str(s1)])]);
return Ok({ let mut items = Vec::new(); { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 2810, 2825))?; position += 1; let mut s4 = value; { let list = s4; let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 2826, 2841))?; position += 1; let mut s5 = value; if ((s5.text().len() as i64) != s0) { let item = s5.to_owned(); items.push(item); } } } } } V::list(items) });
}

fn xsh_12_case_guard(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, ",");
let mut s4 = match s3.borrow().get(s0) { Some(value) => value.to_owned(), None => { return Ok(image.constants[1].clone());
 unreachable!("a guard body that ends") } };
return Ok(s4);
}

fn xsh_13_case_find(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok(match find(s1, "b") { None => { s0 }, Some(value) => { let s3 = value; { rt.mul({ let s4 = s3; s4 }, (2_i64), At(0, 3101, 3114))? } } });
}

fn xsh_14_case_edges(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if s1.starts_with("a") { { (1_i64) } } else { { (0_i64) } });
let mut s4 = (if s1.ends_with("b") { { (2_i64) } } else { { (0_i64) } });
return Ok(rt.add(rt.add(s3, s4, At(0, 3372, 3384))?, s0, At(0, 3372, 3388))?);
}

fn xsh_15_propagated(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(1, At(0, 3528, 3538)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 3528, 3538))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3528, 3539))) }; let right = (1_i64); rt.add(left, right, At(0, 3528, 3543))? });
}

fn xsh_16_returned(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
return { let a0 = rt.sub(s0, (1_i64), At(0, 3598, 3603))?; let prior = rt.enter_call(15, At(0, 3587, 3604)); let result = xsh_15_propagated(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 15, At(0, 3587, 3604))) };
}

fn xsh_17_held(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let mut s2 = { let result = { let a0 = s0; let prior = rt.enter_call(15, At(0, 3658, 3671)); let result = xsh_15_propagated(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 15, At(0, 3658, 3671))) }.map(V::int); rt.settle(result)? };
return unwrap(s2).map(|value| value.borrow().int());
}

fn xsh_18_stated(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<(), Exit> {
if (match { let a0 = s0; let prior = rt.enter_call(16, At(0, 3737, 3748)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 3737, 3748))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3737, 3749))) } < (0_i64)) { return Err::<(), Exit>(failure("negative"));
 }
return Ok(());
}

fn xsh_19_case_path_returned(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(16, At(0, 3822, 3833)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 3822, 3833))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3822, 3834))) }; let right = match { let a0 = (s1.len() as i64); let prior = rt.enter_call(16, At(0, 3837, 3862)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 3837, 3862))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3837, 3863))) }; rt.add(left, right, At(0, 3822, 3863))? });
}

fn xsh_20_case_path_kept(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(17, At(0, 3929, 3936)); let result = xsh_17_held(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 17, At(0, 3929, 3936))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3929, 3937))) }; let right = match { let a0 = (s1.len() as i64); let prior = rt.enter_call(17, At(0, 3940, 3961)); let result = xsh_17_held(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 17, At(0, 3940, 3961))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3940, 3962))) }; rt.add(left, right, At(0, 3929, 3962))? });
}

fn xsh_21_case_path_stated(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
match { let a0 = s0; let prior = rt.enter_call(18, At(0, 4035, 4044)); let result = xsh_18_stated(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 18, At(0, 4035, 4044))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4035, 4045))) };
match { let a0 = (s1.len() as i64); let prior = rt.enter_call(18, At(0, 4047, 4070)); let result = xsh_18_stated(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 18, At(0, 4047, 4070))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4047, 4071))) };
return Ok::<i64, Exit>(s0);
}

fn xsh_22_case_path_handled(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(16, At(0, 4230, 4241)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 4230, 4241))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; match { let a0 = s0; let prior = rt.enter_call(1, At(0, 4245, 4255)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 4245, 4255))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4245, 4256))) } } }; let right = (s1.len() as i64); rt.add(left, right, At(0, 4229, 4275))? });
}

fn xsh_23_case_path_unpropagated(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
if (s1 == "") { return { let a0 = s0; let prior = rt.enter_call(1, At(0, 4353, 4363)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 4353, 4363))) };
 }
return { let a0 = s0; let prior = rt.enter_call(16, At(0, 4382, 4393)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 4382, 4393))) };
}

fn xsh_24_case_spin(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (0_i64);
while ((s1 == "spin") || ((s3 < s0) && (s3 < (3_i64)))) { rt.poll_while(At(0, 4457, 4554))?; s3 = (if (s3 < (1000_i64)) { { rt.add(s3, (1_i64), At(0, 4531, 4539))? } } else { { (0_i64) } });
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
{ let value = { let value = s1; let old = image.shape2.field(s4.borrow(), 4, At(0, 4929, 4946))?.int(); V::int(rt.add(old, value, At(0, 4929, 4946))?) }; image.shape2.store(&mut s4, 4, value, At(0, 4929, 4946))?; }
{ let value = { let value = V::str(s2); V::concat(&[image.shape2.field(s4.borrow(), 0, At(0, 4948, 4965))?.text(), value.text()]) }; image.shape2.store(&mut s4, 0, value, At(0, 4948, 4965))?; }
{ let item = V::int(s1); image.shape2.push(&mut s4, 2, item, At(0, 4967, 4985))?; }
{ let value = V::str(s2); image.shape2.store(&mut s4, 1, value, At(0, 4987, 5003))?; }
return Ok(s4);
}

fn xsh_27_size_name(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
return Ok({ let subject = s0.to_owned(); if subject.borrow().is("Empty") { { image.constants[7].clone() } } else if subject.borrow().is("Short") { { image.constants[8].clone() } } else if subject.borrow().is("Long") { { image.constants[9].clone() } } else { unreachable!("a match that names every variant") } });
}

fn xsh_28_case_variants(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[5].borrow(); let prior = rt.enter_call(25, At(0, 5192, 5205)); let result = xsh_25_size_of(rt, image, a0, a1, a2); rt.leave_call(prior); result }?;
let mut s6 = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[10].borrow(); let prior = rt.enter_call(25, At(0, 5220, 5250)); let result = xsh_25_size_of(rt, image, a0, a1, a2); rt.leave_call(prior); result }?;
let mut s7 = (if same(s3.borrow(), s6.borrow()) { { image.constants[11].clone() } } else { { image.constants[12].clone() } });
let mut s8 = (if (s0 > (1_i64)) { { image.constants[13].clone() } } else { { image.constants[14].clone() } });
if (!same(s3.borrow(), s8.borrow()) && !s3.borrow().is("Short")) { return Ok(V::concat(&[({ let a0 = s3.borrow(); let prior = rt.enter_call(27, At(0, 5374, 5389)); let result = xsh_27_size_name(rt, image, a0); rt.leave_call(prior); result }?).borrow().text(), "!", s7.text()]));
 }
return Ok(V::concat(&[({ let a0 = s3.borrow(); let prior = rt.enter_call(27, At(0, 5444, 5459)); let result = xsh_27_size_name(rt, image, a0); rt.leave_call(prior); result }?).borrow().text(), s7.text(), ({ let a0 = { let a0 = s1; let a1 = s0; let a2 = image.constants[5].borrow(); let prior = rt.enter_call(25, At(0, 5479, 5495)); let result = xsh_25_size_of(rt, image, a0, a1, a2); rt.leave_call(prior); result }?; let prior = rt.enter_call(27, At(0, 5469, 5496)); let result = xsh_27_size_name(rt, image, a0.borrow()); rt.leave_call(prior); result }?).borrow().text()]));
}

fn xsh_29_case_record_stores(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[15].clone(); let f1 = V::int((1_i64)); let f2 = V::str(s1); let f3 = V::empty_list(); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
{ let value = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[5].borrow(); let prior = rt.enter_call(25, At(0, 5715, 5728)); let result = xsh_25_size_of(rt, image, a0, a1, a2); rt.leave_call(prior); result }?; image.shape2.store(&mut s4, 3, value, At(0, 5701, 5729))?; }
{ let value = { let value = s0; let old = image.shape2.field(s4.borrow(), 4, At(0, 5731, 5749))?.int(); V::int(rt.add(old, value, At(0, 5731, 5749))?) }; image.shape2.store(&mut s4, 4, value, At(0, 5731, 5749))?; }
{ let value = { let value = (1_i64); let old = image.shape2.field(s4.borrow(), 4, At(0, 5751, 5769))?.int(); V::int(rt.sub(old, value, At(0, 5751, 5769))?) }; image.shape2.store(&mut s4, 4, value, At(0, 5751, 5769))?; }
let mut s5 = { let a0 = s4.clone(); let a1 = s0; let a2 = "moved"; let prior = rt.enter_call(26, At(0, 5783, 5799)); let result = xsh_26_moved(rt, image, a0, a1, a2); rt.leave_call(prior); result }?;
{ let value = image.shape2.field(s5.borrow(), 2, At(0, 5816, 5826))?.to_owned(); image.shape2.store(&mut s4, 2, value, At(0, 5802, 5827))?; }
{ let item = V::int(s0); image.shape2.push(&mut s4, 2, item, At(0, 5829, 5848))?; }
return Ok(V::list(vec![s3, s4, s5.clone(), { let a0 = s5.clone(); let a1 = (1_i64); let a2 = "again"; let prior = rt.enter_call(26, At(0, 5873, 5902)); let result = xsh_26_moved(rt, image, a0, a1, a2); rt.leave_call(prior); result }?]));
}

fn xsh_30_wound(rt: &mut Runtime<'_>, image: &Image, p0: V, s1: i64) -> Result<V, Exit> {
let s0 = p0.borrow();
let k0 = image.shape2.field(s0, 4, At(0, 6008, 6019))?.int();
let k1 = image.shape2.field(s0, 0, At(0, 6021, 6031))?.to_owned();
let k2 = image.shape2.field(s0, 2, At(0, 6062, 6072))?.to_owned();
let mut s3 = p0;
{ let value = V::int(s1); image.shape2.store(&mut s3, 4, value, At(0, 5975, 5991))?; }
{ let value = { let mut text = String::new(); let part = V::int(k0); rt.show(&mut text, &part, At(0, 6008, 6019))?; text.push_str(k1.text()); let part = V::int(image.shape2.field(s3.borrow(), 4, At(0, 6033, 6043))?.int()); rt.show(&mut text, &part, At(0, 6033, 6043))?; V::string(text) }; image.shape2.store(&mut s3, 0, value, At(0, 5993, 6046))?; }
{ let item = V::int(k2.borrow().count()); image.shape2.push(&mut s3, 2, item, At(0, 6048, 6080))?; }
if ((k2.borrow().count() == 0) || k1.text().is_empty()) { { let value = V::null(); image.shape2.store(&mut s3, 1, value, At(0, 6134, 6150))?; }
 }
return Ok(s3);
}

fn xsh_31_case_record_handed(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[16].clone(); let f1 = V::int(s0); let f2 = V::str(s1); let f3 = V::list(vec![V::int(s0)]); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
s3 = { let a0 = s3; let a1 = (2_i64); let prior = rt.enter_call(30, At(0, 6380, 6395)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
s3 = { let a0 = s3.clone(); let a1 = image.shape2.field(s3.borrow(), 4, At(0, 6419, 6430))?.int(); let prior = rt.enter_call(30, At(0, 6406, 6431)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
let mut s5 = s3.clone();
for mut s6 in [(1_i64), (2_i64)] { rt.poll(At(0, 6455, 6517))?; s3 = { let a0 = { let a0 = s3; let a1 = s6; let a2 = "moved"; let prior = rt.enter_call(26, At(0, 6490, 6508)); let result = xsh_26_moved(rt, image, a0, a1, a2); rt.leave_call(prior); result }?; let a1 = s6; let prior = rt.enter_call(30, At(0, 6484, 6515)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
 }
return Ok(V::list(vec![s4.clone(), s5, s3, { let a0 = s4.clone(); let a1 = (9_i64); let prior = rt.enter_call(30, At(0, 6543, 6558)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?]));
}

fn xsh_32_case_bytes(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s5 = V::list(vec![match byte_at(s1, s0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 6647, 6649))?), Some(value) => { let s3 = value; V::int(s3) } }, match byte_at(s1, rt.sub((0_i64), (1_i64), At(0, 6664, 6666))?) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 6671, 6673))?), Some(value) => { let s4 = value; V::int(s4) } }]);
if (match byte_at(s1, s0) { Some(value) => value, None => (-1_i64) } == (98_i64)) { { let item = V::int((1_i64)); rt.list_push(&mut s5, item); }
 }
if (match byte_at(s1, rt.add(s0, (1_i64), At(0, 6737, 6742))?) { Some(value) => value, None => (-1_i64) } != (44_i64)) { { let item = V::int((2_i64)); rt.list_push(&mut s5, item); }
 }
if ((match byte_at(s1, (0_i64)) { Some(value) => value, None => (-1_i64) } >= (97_i64)) && (match byte_at(s1, (0_i64)) { Some(value) => value, None => (-1_i64) } <= (98_i64))) { { let item = V::int((3_i64)); rt.list_push(&mut s5, item); }
 }
let mut s7 = rt.byte_slice(s1, (0_i64), (1_i64), At(0, 6840, 6861))?;
{ let value = V::list(vec![match ord(s7.text()) { None => V::int((0_i64)), Some(value) => { let s8 = value; V::int(s8) } }, match ord(s1) { None => V::int((0_i64)), Some(value) => { let s9 = value; V::int(s9) } }]); rt.list_extend(&mut s5, &value); }
return Ok(s5);
}

fn xsh_33_case_byte_overflow(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok(match byte_at(s1, rt.add(s0, (9223372036854775807_i64), At(0, 6986, 7009))?) { None => s0, Some(value) => { let s3 = value; s3 } });
}

fn xsh_34_case_division(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = rt.sub(rt.sub((0_i64), (9223372036854775807_i64), At(0, 7078, 7098))?, (1_i64), At(0, 7078, 7102))?;
if (s1 == "") { return Ok(rt.div(s3, rt.sub(s0, (1_i64), At(0, 7119, 7124))?, At(0, 7112, 7125))?);
 }
if (s1 == "ab") { return Ok(rt.rem(s3, s0, At(0, 7151, 7158))?);
 }
return Ok(rt.sub(rt.div(rt.add(rt.mul(s0, (7_i64), At(0, 7180, 7185))?, (3_i64), At(0, 7180, 7189))?, (2_i64), At(0, 7179, 7194))?, rt.rem(s0, rt.sub((s1.len() as i64), (8_i64), At(0, 7202, 7221))?, At(0, 7197, 7222))?, At(0, 7179, 7222))?);
}

fn xsh_35_case_regex(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<bool, Exit> {
let mut s3 = { let text = V::str(s1); rt.matches(image.constants[17].borrow(), text.text(), At(0, 7283, 7310))? };
return Ok((s3 || ((s0 > (1_i64)) && { let text = V::concat(&[s1, (rt.byte_slice("é", (0_i64), (0_i64), At(0, 7354, 7375))?).borrow().text()]); rt.matches(image.constants[18].borrow(), text.text(), At(0, 7331, 7376))? })));
}

fn xsh_36_case_numbers(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = match parse_int(({ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 7450, 7451))?; V::string(text) }).borrow().text()) { Some(value) => value, None => { return Ok(rt.sub((0_i64), (5_i64), At(0, 7480, 7482))?);
 unreachable!("a guard body that ends") } };
let mut s4 = match parse_int(s1) { Some(value) => value, None => { return Ok(s3);
 unreachable!("a guard body that ends") } };
return Ok(rt.add(s3, s4, At(0, 7546, 7559))?);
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
match present({ let a0 = s0; let a1 = s1; let prior = rt.enter_call(37, At(0, 7794, 7809)); let result = xsh_37_lookup(rt, image, a0, a1); rt.leave_call(prior); result }?) { Some(value) => { let mut s4 = value; s3 = V::concat(&[s4.text(), "."]);
 }, None => { if (s0 == (0_i64)) { s3 = { let value = image.constants[20].clone(); V::concat(&[s3.text(), value.text()]) };
 } else { s3 = { let value = V::str(s1); V::concat(&[s3.text(), value.text()]) };
 }
 } }
return Ok(s3);
}

fn xsh_39_case_from_end(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, ",");
let mut s4 = rt.from_end(s3.borrow(), 1, At(0, 8015, 8024))?.to_owned();
if (s0 < (2_i64)) { return Ok(s4);
 }
return Ok(V::concat(&[s4.text(), rt.from_end(s3.borrow(), 3, At(0, 8059, 8068))?.text()]));
}

fn xsh_40_case_decode(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let text = V::concat(&["\"", s1, (if (s0 == (2_i64)) { "" } else { "\"" })]); rt.decode(text.text(), At(0, 8137, 8196)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Ok(image.constants[21].clone());
 unreachable!("a guard body that ends") } } };
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.checks[0], At(0, 8246, 8264)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Ok(image.constants[22].clone());
 unreachable!("a guard body that ends") } } };
return Ok(s4);
}

fn xsh_41_case_decode_error(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let text = (if (s0 > (2_i64)) { { V::str(s1) } } else { { { let mut text = String::new(); text.push_str("["); let part = V::int(s0); rt.show(&mut text, &part, At(0, 8421, 8422))?; text.push_str("]"); V::string(text) } } }); rt.decode(text.text(), At(0, 8380, 8428)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 8380, 8429))) };
return Ok::<V, Exit>(match { let value = s3; rt.require(value, &image.checks[1], At(0, 8435, 8450)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 8435, 8451))) });
}

fn xsh_42_case_ranges(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s4 = { let mut items = Vec::new(); { let start = (1_i64); let end = rt.add(s0, (1_i64), At(0, 8547, 8552))?; let range = rt.range(start, end, At(0, 8538, 8553))?; for value in range { rt.poll(At(0, 8526, 8553))?; let mut s3 = value; let item = V::int(s3); items.push(item); } } V::list(items) };
{ let start = s0; let end = rt.sub(s0, (3_i64), At(0, 8578, 8583))?; let range = rt.range(start, end, At(0, 8569, 8584))?; for value in range { rt.poll(At(0, 8557, 8608))?; let mut s5 = value; { let item = V::int(rt.mul(s5, (10_i64), At(0, 8596, 8605))?); rt.list_push(&mut s4, item); }
 } }
{ let start = s0; let end = s0; let range = rt.range(start, end, At(0, 8624, 8635))?; for value in range { rt.poll(At(0, 8611, 8655))?; let mut s6 = value; { let item = V::int(s6); rt.list_push(&mut s4, item); }
 } }
{ let start = (0_i64); let end = count_chars(s1); let range = rt.range(start, end, At(0, 8670, 8698))?; for value in range { rt.poll(At(0, 8658, 8781))?; let mut s7 = value; if (s7 == (1_i64)) { continue;
 }
if (s7 > (3_i64)) { break;
 }
{ let item = V::int(rt.add(s7, (100_i64), At(0, 8766, 8776))?); rt.list_push(&mut s4, item); }
 } }
return Ok(s4);
}

fn xsh_43_case_range_ends(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (0_i64);
{ let start = rt.sub((9223372036854775807_i64), s0, At(0, 8877, 8900))?; let end = (9223372036854775807_i64); let range = rt.range(start, end, At(0, 8871, 8922))?; for value in range { rt.poll(At(0, 8859, 8962))?; let mut s4 = value; s3 = { let value = rt.sub(s4, (9223372036854775800_i64), At(0, 8934, 8960))?; rt.add(s3, value, At(0, 8925, 8960))? };
 } }
{ let start = rt.add(s3, (s1.len() as i64), At(0, 8983, 9006))?; let end = rt.sub(s3, (90_i64), At(0, 9008, 9018))?; let range = rt.range(start, end, At(0, 8977, 9019))?; for value in range { rt.poll(At(0, 8965, 9059))?; let mut s5 = value; if (s5 < s3) { break;
 }
s3 = { let value = (1_i64); rt.add(s3, value, At(0, 9047, 9057))? };
 } }
{ let start = rt.sub((0_i64), (9223372036854775807_i64), At(0, 9080, 9100))?; let end = (if (s0 > (3_i64)) { { (9223372036854775807_i64) } } else { { rt.sub((0_i64), (9223372036854775807_i64), At(0, 9142, 9165))? } }); let range = rt.range(start, end, At(0, 9074, 9168))?; for value in range { rt.poll(At(0, 9062, 9186))?; let mut s6 = value; s3 = { let value = s6; rt.add(s3, value, At(0, 9171, 9184))? };
 } }
return Ok(s3);
}

fn xsh_44_case_map_index(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = V::empty_map();
let mut s4 = V::empty_map();
{ let list = rt.split(s1, ","); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 9320, 9405))?; position += 1; let mut s5 = value; { let key = (s5.text().len() as i64); let value = V::int(s0); rt.int_map_store(&mut s3, key, value); }
{ let key = s0; let value = V::list(vec![s5.to_owned(), V::str(s1)]); rt.int_map_store(&mut s4, key, value); }
 } }
let mut s6 = rt.int_at(s4.borrow(), s0, At(0, 9418, 9427))?.to_owned();
return Ok(rt.add(rt.add(rt.add(rt.int_at(s3.borrow(), (1_i64), At(0, 9430, 9439))?.int(), s6.borrow().count(), At(0, 9430, 9451))?, count_chars(rt.list_at(rt.int_at(s4.borrow(), s0, At(0, 9454, 9463))?, (1_i64), At(0, 9454, 9466))?.text()), At(0, 9430, 9480))?, (if (s0 > (3_i64)) { { rt.int_at(s3.borrow(), s0, At(0, 9495, 9504))?.int() } } else { { (0_i64) } }), At(0, 9430, 9518))?);
}

fn xsh_45_case_join(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, ",");
let mut s5 = { let mut items = Vec::new(); { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 9614, 9631))?; position += 1; let mut s4 = value; if ((s4.text().len() as i64) > (40_i64)) { let item = s4.to_owned(); items.push(item); } } } V::list(items) };
return Ok(V::concat(&[(rt.join(s3.borrow(), image.constants[23].borrow(), At(0, 9659, 9674))?).borrow().text(), (rt.join(s3.borrow(), image.constants[24].borrow(), At(0, 9677, 9691))?).borrow().text(), (rt.join(s5.borrow(), (V::str(s1)).borrow(), At(0, 9694, 9709))?).borrow().text(), (rt.join((V::list(vec![{ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 9716, 9717))?; V::string(text) }, V::str(s1)])).borrow(), (V::str(s1)).borrow(), At(0, 9712, 9737))?).borrow().text()]));
}

fn xsh_46_case_constant_records(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[24].clone(); let f1 = V::empty_list(); let f2 = V::null(); image.shape3.record([f1, f2, f0]) };
let mut s4 = image.constants[25].clone();
{ let value = V::int(s0); image.shape3.store(&mut s4, 1, value, At(0, 9858, 9871))?; }
{ let item = V::int(s0); image.shape3.push(&mut s4, 0, item, At(0, 9873, 9887))?; }
let mut s5 = V::list(vec![image.constants[26].clone(), s4.clone(), s3.clone()]);
if text_in("a", s1) { { let item = image.constants[27].clone(); rt.list_push(&mut s5, item); }
 }
return Ok(s5);
}

fn xsh_49_case_record_field_order(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let f0 = V::int(rt.add(s0, (1_i64), At(0, 10839, 10844))?); let f1 = V::int(rt.add(rt.add(s0, (s1.len() as i64), At(0, 10852, 10871))?, (2_i64), At(0, 10852, 10875))?); image.shape4.record([f1, f0]) });
}

fn xsh_50_record_list_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
if (s0 < (0_i64)) { return Err::<V, Exit>(failure("negative item"));
 }
return Ok::<V, Exit>({ let f0 = V::str(s1); let f1 = V::bool((s0 == (0_i64))); let f2 = V::int(rt.add(s0, (1_i64), At(0, 11088, 11093))?); let f3 = V::int(rt.add(s0, (2_i64), At(0, 11101, 11106))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_51_case_record_direct_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok::<V, Exit>({ let mut items = Vec::new(); { let list = V::list(vec![V::int(s0), V::int((0_i64))]); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 11225, 11240))?; position += 1; let mut s3 = value.int(); let item = match { let a0 = s3; let a1 = s1; let prior = rt.enter_call(50, At(0, 11198, 11223)); let result = xsh_50_record_list_item(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 50, At(0, 11198, 11223))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11198, 11224))) }; items.push(item); } } V::list(items) });
}

fn xsh_52_record_mixed_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
if (s0 < (0_i64)) { return Err::<V, Exit>(failure("negative item"));
 }
return Ok::<V, Exit>({ let f0 = V::str(s1); let f1 = V::bool((s0 == (0_i64))); let f2 = V::int(rt.add(s0, (1_i64), At(0, 11387, 11392))?); let f3 = V::int(rt.add(s0, (2_i64), At(0, 11400, 11405))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_53_case_record_mixed_consumer(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let a0 = s0; let a1 = s1; let prior = rt.enter_call(52, At(0, 11570, 11596)); let result = xsh_52_record_mixed_item(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 52, At(0, 11570, 11596))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11570, 11597))) };
let mut s5 = { let mut items = Vec::new(); { let list = V::list(vec![V::int((0_i64)), V::int(s0)]); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 11640, 11655))?; position += 1; let mut s4 = value.int(); let item = match { let a0 = s4; let a1 = s1; let prior = rt.enter_call(52, At(0, 11612, 11638)); let result = xsh_52_record_mixed_item(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 52, At(0, 11612, 11638))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11612, 11639))) }; items.push(item); } } V::list(items) };
return Ok::<V, Exit>({ let f0 = V::int(image.shape5.field(s3.borrow(), 1, At(0, 11670, 11680))?.int()); let f1 = s5; image.shape6.record([f0, f1]) });
}

fn xsh_54_record_narrow(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
return Ok(s0.to_owned());
}

fn xsh_55_case_record_width(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = V::int(s0); let f1 = V::str(s1); image.shape7.record([f1, f0]) };
return Ok({ let a0 = s3.borrow(); let prior = rt.enter_call(54, At(0, 11891, 11911)); let result = xsh_54_record_narrow(rt, image, a0); rt.leave_call(prior); result }?);
}

fn xsh_56_long_list_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64, s2: &str) -> Result<V, Exit> {
if (s0 == rt.sub(s1, (1_i64), At(0, 12202, 12208))?) { return Err::<V, Exit>({ let s4 = image.constants[28].clone(); { let s5 = s1; raise("Case", "Case", "Failed", vec![("message", s4), ("code", V::int(s5))]) } });
 }
return Ok::<V, Exit>({ let f0 = V::str(s2); let f1 = V::bool((s1 == (0_i64))); let f2 = V::int(s1); let f3 = V::int(rt.add(s1, (1_i64), At(0, 12259, 12265))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_57_case_long_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(5); let item = match { let a0 = s0; let a1 = (0_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12348, 12374)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12348, 12374))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12348, 12375))) }; items.push(item); let item = match { let a0 = s0; let a1 = (1_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12377, 12403)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12377, 12403))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12377, 12404))) }; items.push(item); let item = match { let a0 = s0; let a1 = (2_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12406, 12432)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12406, 12432))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12406, 12433))) }; items.push(item); let item = match { let a0 = s0; let a1 = (3_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12441, 12467)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12441, 12467))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12441, 12468))) }; items.push(item); let item = match { let a0 = s0; let a1 = (4_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12470, 12496)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12470, 12496))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12470, 12497))) }; items.push(item); V::list(items) });
}

fn xsh_58_case_long_nested(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let mut items = Vec::with_capacity(5); let item = { let mut items = Vec::with_capacity(5); let item = V::int(s0); items.push(item); let item = V::int((0_i64)); items.push(item); let item = V::int((1_i64)); items.push(item); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((1_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); let item = V::int((4_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((4_i64)); items.push(item); let item = V::int((5_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((3_i64)); items.push(item); let item = V::int((4_i64)); items.push(item); let item = V::int((5_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((6_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::new(); { let start = (0_i64); let end = rt.rem((s1.len() as i64), (6_i64), At(0, 12795, 12814))?; let range = rt.range(start, end, At(0, 12786, 12815))?; for value in range { rt.poll(At(0, 12777, 12815))?; let mut s3 = value; let item = V::int(s3); items.push(item); } } V::list(items) }; items.push(item); V::list(items) });
}

fn xsh_59_case_long_record_snapshots(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[29].clone(); let f1 = V::int(s0); let f2 = V::str(s1); let f3 = V::list(vec![V::int(s0)]); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
s3 = { let a0 = s3; let a1 = (2_i64); let prior = rt.enter_call(30, At(0, 12964, 12979)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
let mut s5 = s3.clone();
s3 = { let a0 = s3; let a1 = (3_i64); let prior = rt.enter_call(30, At(0, 13011, 13026)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
return Ok({ let mut items = Vec::with_capacity(6); let item = s4.clone(); items.push(item); let item = s5.clone(); items.push(item); let item = s3.clone(); items.push(item); let item = { let a0 = s4.clone(); let a1 = (9_i64); let prior = rt.enter_call(30, At(0, 13053, 13069)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = { let a0 = s5.clone(); let a1 = (10_i64); let prior = rt.enter_call(30, At(0, 13071, 13088)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = { let a0 = s3.clone(); let a1 = (11_i64); let prior = rt.enter_call(30, At(0, 13090, 13106)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); V::list(items) });
}

fn xsh_60_case_list_shapes(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::empty_list();
let mut s4 = V::list(vec![V::int(s0), V::int((s1.len() as i64)), V::int((0_i64)), V::int((1_i64))]);
let mut s5 = image.constants[30].clone();
return Ok(V::list(vec![s3, s4, s5]));
}

fn xsh_61_long_word(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 13423, 13424))?; text.push_str(s1); V::string(text) });
}

fn xsh_62_case_long_checks_defaults(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let text = (if (s0 > (2_i64)) { { V::str(s1) } } else { { image.constants[33].clone() } }); rt.decode(text.text(), At(0, 13662, 13712)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 13662, 13713))) };
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.checks[2], At(0, 13730, 13748)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 13730, 13749))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(6); let item = { let a0 = (2_i64); let a1 = "default"; let prior = rt.enter_call(61, At(0, 13756, 13767)); let result = xsh_61_long_word(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = { let a0 = s0; let a1 = "default"; let prior = rt.enter_call(61, At(0, 13769, 13781)); let result = xsh_61_long_word(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = { let a0 = s0; let a1 = s1; let prior = rt.enter_call(61, At(0, 13783, 13808)); let result = xsh_61_long_word(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = match image.constants[34].borrow().text_entry("a") { Some(value) => value.to_owned(), None => image.constants[24].clone() }; items.push(item); let item = s4; items.push(item); let item = V::str(s1); items.push(item); V::list(items) });
}

fn xsh_63_case_bytes_reads(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s6 = V::list(vec![V::int(image.constants[35].borrow().count()), match rt.byte_at(image.constants[35].borrow(), s0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 14038, 14040))?), Some(value) => { let s3 = value; V::int(s3) } }, match rt.byte_at(image.constants[35].borrow(), rt.sub((0_i64), (1_i64), At(0, 14063, 14065))?) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 14070, 14072))?), Some(value) => { let s4 = value; V::int(s4) } }, match rt.byte_at(image.constants[35].borrow(), (40_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 14102, 14104))?), Some(value) => { let s5 = value; V::int(s5) } }]);
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), s0) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 14155, 14157))?), Some(value) => { let s7 = value; V::int(s7) } }, match rt.bytes_read_be(image.constants[35].borrow(), (4_i64), s0) { None => V::int(rt.sub((0_i64), (5_i64), At(0, 14196, 14198))?), Some(value) => { let s8 = value; V::int(s8) } }]); rt.list_extend(&mut s6, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (8_i64), (1_i64)) { None => V::int(rt.sub((0_i64), (6_i64), At(0, 14249, 14251))?), Some(value) => { let s9 = value; V::int(s9) } }, match rt.bytes_read_be(image.constants[35].borrow(), (8_i64), (1_i64)) { None => V::int(rt.sub((0_i64), (7_i64), At(0, 14290, 14292))?), Some(value) => { let s10 = value; V::int(s10) } }]); rt.list_extend(&mut s6, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (2_i64), (2_i64)) { None => V::int(rt.sub((0_i64), (8_i64), At(0, 14343, 14345))?), Some(value) => { let s11 = value; V::int(s11) } }, match rt.bytes_read_le(image.constants[35].borrow(), (3_i64), (2_i64)) { None => V::int(rt.sub((0_i64), (9_i64), At(0, 14384, 14386))?), Some(value) => { let s12 = value; V::int(s12) } }, match rt.bytes_read_le(image.constants[35].borrow(), (1_i64), (40_i64)) { None => V::int(rt.sub((0_i64), (10_i64), At(0, 14426, 14429))?), Some(value) => { let s13 = value; V::int(s13) } }]); rt.list_extend(&mut s6, &value); }
if (match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), (0_i64)) { None => (0_i64), Some(value) => { let s14 = value; s14 } } > (0_i64)) { { let item = V::int((1_i64)); rt.list_push(&mut s6, item); }
 }
if (rt.byte_at(image.constants[35].borrow(), (1_i64)) == Some((98_i64))) { { let item = V::int((2_i64)); rt.list_push(&mut s6, item); }
 }
if (image.constants[35].borrow().count() == 0) { { let item = V::int((3_i64)); rt.list_push(&mut s6, item); }
 }
return Ok(s6);
}

fn xsh_64_case_bytes_sum(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if (s0 < (0_i64)) { { (0_i64) } } else if (s0 > image.constants[35].borrow().count()) { { image.constants[35].borrow().count() } } else { { s0 } });
let mut s4 = (0_i64);
let mut s5 = (0_i64);
{ let bytes = image.constants[35].borrow(); for byte in bytes.bytes() { rt.poll(At(0, 14783, 14881))?; let mut s6 = *byte as i64; if (s5 < s3) { s4 = { let value = rt.mul(s6, rt.add(s5, (1_i64), At(0, 14850, 14859))?, At(0, 14842, 14860))?; rt.add(s4, value, At(0, 14833, 14860))? };
 }
s5 = { let value = (1_i64); rt.add(s5, value, At(0, 14867, 14878))? };
 } }
return Ok(rt.add(s4, s5, At(0, 14884, 14897))?);
}

fn xsh_65_case_bytes_pack(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match rt.bytes_pack_le(s0, (8_i64), At(0, 14977, 14996)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 14977, 14997))) };
let mut s4 = match rt.bytes_pack_be(s0, (4_i64), At(0, 15010, 15029)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 15010, 15030))) };
let mut s5 = match { let endian = image.constants[36].clone(); rt.bytes_pack_signed(s0, (8_i64), endian.text(), At(0, 15046, 15075)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 15046, 15076))) };
let mut s6 = match { let endian = image.constants[37].clone(); rt.bytes_pack_signed(s0, (4_i64), endian.text(), At(0, 15096, 15125)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 15096, 15126))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(10); let item = V::int(s3.borrow().count()); items.push(item); let item = V::int(s4.borrow().count()); items.push(item); let item = V::int(s5.borrow().count()); items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = match rt.byte_at(s3.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 15207, 15209))?), Some(value) => { let s7 = value; V::int(s7) } }; items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 15229, 15231))?), Some(value) => { let s8 = value; V::int(s8) } }; items.push(item); let item = match rt.byte_at(s3.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 15258, 15260))?), Some(value) => { let s9 = value; V::int(s9) } }; items.push(item); let item = match rt.byte_at(s5.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 15283, 15285))?), Some(value) => { let s10 = value; V::int(s10) } }; items.push(item); let item = match rt.byte_at(s6.borrow(), (3_i64)) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 15312, 15314))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.bytes_read_le(s3.borrow(), (8_i64), (0_i64)) { None => V::int(rt.sub((0_i64), (5_i64), At(0, 15345, 15347))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); V::list(items) });
}

fn xsh_66_case_bytes_pack_errors(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match rt.bytes_pack_le(s0, (3_i64), At(0, 15431, 15450)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[38].clone() } };
let mut s4 = match rt.bytes_pack_be(s0, (4_i64), At(0, 15477, 15496)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[39].clone() } };
return Ok(V::list(vec![V::int(s3.borrow().count()), V::int(s4.borrow().count()), match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 15565, 15567))?), Some(value) => { let s5 = value; V::int(s5) } }, match rt.byte_at(s4.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 15590, 15592))?), Some(value) => { let s6 = value; V::int(s6) } }]));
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
    Native { index: 63, name: "case_bytes_reads", depth: 1, fallible: false, run: |rt, image, args| xsh_63_case_bytes_reads(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 64, name: "case_bytes_sum", depth: 1, fallible: false, run: |rt, image, args| xsh_64_case_bytes_sum(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 65, name: "case_bytes_pack", depth: 1, fallible: true, run: |rt, image, args| xsh_65_case_bytes_pack(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 66, name: "case_bytes_pack_errors", depth: 1, fallible: false, run: |rt, image, args| xsh_66_case_bytes_pack_errors(rt, image, args.at(0).int(), args.at(1).text()) },
];
