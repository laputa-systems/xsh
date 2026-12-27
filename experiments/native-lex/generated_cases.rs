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
        let mut constants = Vec::with_capacity(59);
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
        constants.push(V::bytes(&[]));
        constants.push(V::bytes(&[120]));
        constants.push(V::bytes(&[97, 98, 99, 100]));
        constants.push(V::bytes(&[88, 89]));
        constants.push(V::list(vec![V::str("ab"), V::str("cd")]));
        constants.push(V::list(vec![V::int(5_i64), V::int(6_i64), V::int(7_i64), V::int(8_i64)]));
        constants.push(rt.prepared(84, 2348)?);
        constants.push(rt.prepared(84, 2360)?);
        constants.push(rt.prepared(84, 2370)?);
        constants.push(rt.prepared(84, 2376)?);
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
while (s5 < s3.borrow().count()) { rt.poll_while(At(0, 737, 798))?; { let item = V::int(s5); rt.list_push(&mut s4, item); }
s5 = { let value = (1_i64); rt.add(s5, value, At(0, 785, 796))? };
 }
if (s0 == (1_i64)) { { let key = rt.add(s5, (1_i64), At(0, 819, 829))?; let value = V::int(rt.add((9223372036854775807_i64), s5, At(0, 833, 861))?); rt.list_store(&mut s4, key, value, At(0, 813, 861))?; }
 }
if (s0 == (2_i64)) { { let key = rt.add((9223372036854775807_i64), s5, At(0, 884, 912))?; let value = V::int(rt.list_at(s4.borrow(), rt.add(s5, (1_i64), At(0, 922, 932))?, At(0, 916, 933))?.int()); rt.list_store(&mut s4, key, value, At(0, 878, 933))?; }
 }
if (s0 == (3_i64)) { s5 = rt.sub(rt.list_at(s4.borrow(), rt.add(s5, (1_i64), At(0, 965, 975))?, At(0, 959, 976))?.int(), rt.list_at(s4.borrow(), rt.add(s5, (2_i64), At(0, 985, 995))?, At(0, 979, 996))?.int(), At(0, 959, 996))?;
 }
let mut s6 = s4.clone();
{ let key = (0_i64); let value = V::int((100_i64)); rt.list_store(&mut s4, key, value, At(0, 1022, 1037))?; }
{ let item = V::int((200_i64)); rt.list_push(&mut s4, item); }
let mut s7 = V::empty_map();
{ let key = (1_i64); let value = V::int((1_i64)); rt.int_map_store(&mut s7, key, value); }
let mut s8 = s7.clone();
{ let key = (1_i64); let value = V::int((2_i64)); rt.int_map_store(&mut s7, key, value); }
{ let key = (2_i64); let value = V::int((3_i64)); rt.int_map_store(&mut s7, key, value); }
let mut s9 = (0_i64);
{ let list = s4.clone(); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 1173, 1225))?; position += 1; let mut s10 = value.int(); { let key = (1_i64); let value = V::int(s10); rt.list_store(&mut s4, key, value, At(0, 1193, 1209))?; }
s9 = { let value = s10; rt.add(s9, value, At(0, 1210, 1223))? };
 } }
return Ok({ let f0 = s6; let f1 = s4; let f2 = s8; let f3 = s7; let f4 = V::int(s9); image.shape0.record([f1, f0, f3, f2, f4]) });
}

fn xsh_1_checked(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
if (s0 < (2_i64)) { return Err::<i64, Exit>({ let s2 = image.constants[0].clone(); { let s3 = s0; raise("Case", "Case", "Failed", vec![("message", s2), ("code", V::int(s3))]) } });
 }
return Ok::<i64, Exit>(s0);
}

fn xsh_2_case_kept_result(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let result = { let a0 = s0; let prior = rt.enter_call(1, At(0, 1573, 1583)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1573, 1583))) }.map(V::int); rt.settle(result)? };
let mut s4 = match { let a0 = (s1.len() as i64); let prior = rt.enter_call(1, At(0, 1598, 1622)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1598, 1622))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 1598, 1623))) };
if (s0 == (7_i64)) { return unwrap(s3).map(|value| value.borrow().int());
 }
return Ok::<i64, Exit>(s4);
}

fn xsh_3_case_result_items(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = V::empty_list();
{ let item = { let result = { let a0 = s0; let prior = rt.enter_call(1, At(0, 1753, 1763)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1753, 1763))) }.map(V::int); rt.settle(result)? }; rt.list_push(&mut s3, item); }
{ let item = { let result = { let a0 = (s1.len() as i64); let prior = rt.enter_call(1, At(0, 1777, 1801)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1777, 1801))) }.map(V::int); rt.settle(result)? }; rt.list_push(&mut s3, item); }
return Ok::<i64, Exit>(rt.add(s3.borrow().count(), match unwrap(rt.list_at(s3.borrow(), (0_i64), At(0, 1823, 1831))?.to_owned()).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (40_i64) } }, At(0, 1808, 1838))?);
}

fn xsh_4_case_result_choice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if (s1 == "") { { { let result = { let a0 = s0; let prior = rt.enter_call(1, At(0, 1934, 1944)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1934, 1944))) }.map(V::int); rt.settle(result)? } } } else { { { let result = { let a0 = (3_i64); let prior = rt.enter_call(1, At(0, 1954, 1964)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 1954, 1964))) }.map(V::int); rt.settle(result)? } } });
return Ok::<i64, Exit>(rt.add(match unwrap(s3).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (100_i64) } }, (1_i64), At(0, 1972, 1991))?);
}

fn xsh_5_case_result_record(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let f0 = { let result = { let a0 = s0; let prior = rt.enter_call(1, At(0, 2059, 2069)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 2059, 2069))) }.map(V::int); rt.settle(result)? }; let f1 = V::int((s1.len() as i64)); image.shape1.record([f0, f1]) });
}

fn xsh_6_case_unsigned_let(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let value = rt.sub(s0, (2_i64), At(0, 2169, 2174))?; rt.unsigned(value, "value", "UInt", At(0, 2152, 2175))? };
return Ok(rt.add(s3, (s1.len() as i64), At(0, 2177, 2199))?);
}

fn xsh_7_case_unsigned_assign(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let value = (s1.len() as i64); rt.unsigned(value, "value", "UInt", At(0, 2259, 2292))? };
s3 = { let value = s0; rt.unsigned(value, "assignment", "UInt", At(0, 2294, 2303))? };
s3 = { let value = { let value = (1_i64); rt.sub(s3, value, At(0, 2305, 2315))? }; rt.unsigned(value, "assignment", "UInt", At(0, 2305, 2315))? };
return Ok(s3);
}

fn xsh_8_case_parts(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok(rt.add((rt.split(s1, "")).borrow().count(), rt.mul((rt.split(s1, ",")).borrow().count(), s0, At(0, 2394, 2419))?, At(0, 2371, 2419))?);
}

fn xsh_9_case_call_order(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(1, At(0, 2571, 2581)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 2571, 2581))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2571, 2582))) }; let right = match { let a0 = rt.sub((s1.len() as i64), (1_i64), At(0, 2593, 2612))?; let prior = rt.enter_call(1, At(0, 2585, 2613)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 2585, 2613))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2585, 2614))) }; rt.add(left, right, At(0, 2571, 2614))? });
}

fn xsh_10_case_written_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::list(vec![V::int(s0), V::int((2_i64))]);
{ let list = s3.clone(); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 2769, 2852))?; position += 1; let mut s4 = value.int(); { let item = V::int(rt.add(s4, (s1.len() as i64), At(0, 2806, 2829))?); rt.list_push(&mut s3, item); }
{ let key = (0_i64); let value = V::int((9_i64)); rt.list_store(&mut s3, key, value, At(0, 2835, 2849))?; }
 } }
return Ok(s3);
}

fn xsh_11_case_kept_items(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::list(vec![rt.split(s1, ","), V::list(vec![V::str(s1)])]);
return Ok({ let mut items = Vec::new(); { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 2968, 2983))?; position += 1; let mut s4 = value; { let list = s4; let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 2984, 2999))?; position += 1; let mut s5 = value; if ((s5.text().len() as i64) != s0) { let item = s5.to_owned(); items.push(item); } } } } } V::list(items) });
}

fn xsh_12_case_guard(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, ",");
let mut s4 = match s3.borrow().get(s0) { Some(value) => value.to_owned(), None => { return Ok(image.constants[1].clone());
 unreachable!("a guard body that ends") } };
return Ok(s4);
}

fn xsh_13_case_find(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok(match find(s1, "b") { None => { s0 }, Some(value) => { let s3 = value; { rt.mul({ let s4 = s3; s4 }, (2_i64), At(0, 3259, 3272))? } } });
}

fn xsh_14_case_edges(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if s1.starts_with("a") { { (1_i64) } } else { { (0_i64) } });
let mut s4 = (if s1.ends_with("b") { { (2_i64) } } else { { (0_i64) } });
return Ok(rt.add(rt.add(s3, s4, At(0, 3530, 3542))?, s0, At(0, 3530, 3546))?);
}

fn xsh_15_propagated(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(1, At(0, 3686, 3696)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 3686, 3696))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3686, 3697))) }; let right = (1_i64); rt.add(left, right, At(0, 3686, 3701))? });
}

fn xsh_16_returned(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
return { let a0 = rt.sub(s0, (1_i64), At(0, 3756, 3761))?; let prior = rt.enter_call(15, At(0, 3745, 3762)); let result = xsh_15_propagated(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 15, At(0, 3745, 3762))) };
}

fn xsh_17_held(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let mut s2 = { let result = { let a0 = s0; let prior = rt.enter_call(15, At(0, 3816, 3829)); let result = xsh_15_propagated(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 15, At(0, 3816, 3829))) }.map(V::int); rt.settle(result)? };
return unwrap(s2).map(|value| value.borrow().int());
}

fn xsh_18_stated(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<(), Exit> {
if (match { let a0 = s0; let prior = rt.enter_call(16, At(0, 3895, 3906)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 3895, 3906))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3895, 3907))) } < (0_i64)) { return Err::<(), Exit>(failure("negative"));
 }
return Ok(());
}

fn xsh_19_case_path_returned(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(16, At(0, 3980, 3991)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 3980, 3991))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3980, 3992))) }; let right = match { let a0 = (s1.len() as i64); let prior = rt.enter_call(16, At(0, 3995, 4020)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 3995, 4020))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3995, 4021))) }; rt.add(left, right, At(0, 3980, 4021))? });
}

fn xsh_20_case_path_kept(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(17, At(0, 4087, 4094)); let result = xsh_17_held(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 17, At(0, 4087, 4094))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4087, 4095))) }; let right = match { let a0 = (s1.len() as i64); let prior = rt.enter_call(17, At(0, 4098, 4119)); let result = xsh_17_held(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 17, At(0, 4098, 4119))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4098, 4120))) }; rt.add(left, right, At(0, 4087, 4120))? });
}

fn xsh_21_case_path_stated(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
match { let a0 = s0; let prior = rt.enter_call(18, At(0, 4193, 4202)); let result = xsh_18_stated(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 18, At(0, 4193, 4202))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4193, 4203))) };
match { let a0 = (s1.len() as i64); let prior = rt.enter_call(18, At(0, 4205, 4228)); let result = xsh_18_stated(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 18, At(0, 4205, 4228))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4205, 4229))) };
return Ok::<i64, Exit>(s0);
}

fn xsh_22_case_path_handled(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; let prior = rt.enter_call(16, At(0, 4388, 4399)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 4388, 4399))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; match { let a0 = s0; let prior = rt.enter_call(1, At(0, 4403, 4413)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 4403, 4413))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4403, 4414))) } } }; let right = (s1.len() as i64); rt.add(left, right, At(0, 4387, 4433))? });
}

fn xsh_23_case_path_unpropagated(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
if (s1 == "") { return { let a0 = s0; let prior = rt.enter_call(1, At(0, 4511, 4521)); let result = xsh_1_checked(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 1, At(0, 4511, 4521))) };
 }
return { let a0 = s0; let prior = rt.enter_call(16, At(0, 4540, 4551)); let result = xsh_16_returned(rt, image, a0); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 16, At(0, 4540, 4551))) };
}

fn xsh_24_case_spin(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (0_i64);
while ((s1 == "spin") || ((s3 < s0) && (s3 < (3_i64)))) { rt.poll_while(At(0, 4615, 4712))?; s3 = (if (s3 < (1000_i64)) { { rt.add(s3, (1_i64), At(0, 4689, 4697))? } } else { { (0_i64) } });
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
{ let value = { let value = s1; let old = image.shape2.field(s4.borrow(), 4, At(0, 5087, 5104))?.int(); V::int(rt.add(old, value, At(0, 5087, 5104))?) }; image.shape2.store(&mut s4, 4, value, At(0, 5087, 5104))?; }
{ let value = { let value = V::str(s2); V::concat(&[image.shape2.field(s4.borrow(), 0, At(0, 5106, 5123))?.text(), value.text()]) }; image.shape2.store(&mut s4, 0, value, At(0, 5106, 5123))?; }
{ let item = V::int(s1); image.shape2.push(&mut s4, 2, item, At(0, 5125, 5143))?; }
{ let value = V::str(s2); image.shape2.store(&mut s4, 1, value, At(0, 5145, 5161))?; }
return Ok(s4);
}

fn xsh_27_size_name(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
return Ok({ let subject = s0.to_owned(); if subject.borrow().is("Empty") { { image.constants[7].clone() } } else if subject.borrow().is("Short") { { image.constants[8].clone() } } else if subject.borrow().is("Long") { { image.constants[9].clone() } } else { unreachable!("a match that names every variant") } });
}

fn xsh_28_case_variants(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[5].borrow(); let prior = rt.enter_call(25, At(0, 5350, 5363)); let result = xsh_25_size_of(rt, image, a0, a1, a2); rt.leave_call(prior); result }?;
let mut s6 = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[10].borrow(); let prior = rt.enter_call(25, At(0, 5378, 5408)); let result = xsh_25_size_of(rt, image, a0, a1, a2); rt.leave_call(prior); result }?;
let mut s7 = (if same(s3.borrow(), s6.borrow()) { { image.constants[11].clone() } } else { { image.constants[12].clone() } });
let mut s8 = (if (s0 > (1_i64)) { { image.constants[13].clone() } } else { { image.constants[14].clone() } });
if (!same(s3.borrow(), s8.borrow()) && !s3.borrow().is("Short")) { return Ok(V::concat(&[({ let a0 = s3.borrow(); let prior = rt.enter_call(27, At(0, 5532, 5547)); let result = xsh_27_size_name(rt, image, a0); rt.leave_call(prior); result }?).borrow().text(), "!", s7.text()]));
 }
return Ok(V::concat(&[({ let a0 = s3.borrow(); let prior = rt.enter_call(27, At(0, 5602, 5617)); let result = xsh_27_size_name(rt, image, a0); rt.leave_call(prior); result }?).borrow().text(), s7.text(), ({ let a0 = { let a0 = s1; let a1 = s0; let a2 = image.constants[5].borrow(); let prior = rt.enter_call(25, At(0, 5637, 5653)); let result = xsh_25_size_of(rt, image, a0, a1, a2); rt.leave_call(prior); result }?; let prior = rt.enter_call(27, At(0, 5627, 5654)); let result = xsh_27_size_name(rt, image, a0.borrow()); rt.leave_call(prior); result }?).borrow().text()]));
}

fn xsh_29_case_record_stores(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[15].clone(); let f1 = V::int((1_i64)); let f2 = V::str(s1); let f3 = V::empty_list(); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
{ let value = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[5].borrow(); let prior = rt.enter_call(25, At(0, 5873, 5886)); let result = xsh_25_size_of(rt, image, a0, a1, a2); rt.leave_call(prior); result }?; image.shape2.store(&mut s4, 3, value, At(0, 5859, 5887))?; }
{ let value = { let value = s0; let old = image.shape2.field(s4.borrow(), 4, At(0, 5889, 5907))?.int(); V::int(rt.add(old, value, At(0, 5889, 5907))?) }; image.shape2.store(&mut s4, 4, value, At(0, 5889, 5907))?; }
{ let value = { let value = (1_i64); let old = image.shape2.field(s4.borrow(), 4, At(0, 5909, 5927))?.int(); V::int(rt.sub(old, value, At(0, 5909, 5927))?) }; image.shape2.store(&mut s4, 4, value, At(0, 5909, 5927))?; }
let mut s5 = { let a0 = s4.clone(); let a1 = s0; let a2 = "moved"; let prior = rt.enter_call(26, At(0, 5941, 5957)); let result = xsh_26_moved(rt, image, a0, a1, a2); rt.leave_call(prior); result }?;
{ let value = image.shape2.field(s5.borrow(), 2, At(0, 5974, 5984))?.to_owned(); image.shape2.store(&mut s4, 2, value, At(0, 5960, 5985))?; }
{ let item = V::int(s0); image.shape2.push(&mut s4, 2, item, At(0, 5987, 6006))?; }
return Ok(V::list(vec![s3, s4, s5.clone(), { let a0 = s5.clone(); let a1 = (1_i64); let a2 = "again"; let prior = rt.enter_call(26, At(0, 6031, 6060)); let result = xsh_26_moved(rt, image, a0, a1, a2); rt.leave_call(prior); result }?]));
}

fn xsh_30_wound(rt: &mut Runtime<'_>, image: &Image, p0: V, s1: i64) -> Result<V, Exit> {
let s0 = p0.borrow();
let k0 = image.shape2.field(s0, 4, At(0, 6166, 6177))?.int();
let k1 = image.shape2.field(s0, 0, At(0, 6179, 6189))?.to_owned();
let k2 = image.shape2.field(s0, 2, At(0, 6220, 6230))?.to_owned();
let mut s3 = p0;
{ let value = V::int(s1); image.shape2.store(&mut s3, 4, value, At(0, 6133, 6149))?; }
{ let value = { let mut text = String::new(); let part = V::int(k0); rt.show(&mut text, &part, At(0, 6166, 6177))?; text.push_str(k1.text()); let part = V::int(image.shape2.field(s3.borrow(), 4, At(0, 6191, 6201))?.int()); rt.show(&mut text, &part, At(0, 6191, 6201))?; V::string(text) }; image.shape2.store(&mut s3, 0, value, At(0, 6151, 6204))?; }
{ let item = V::int(k2.borrow().count()); image.shape2.push(&mut s3, 2, item, At(0, 6206, 6238))?; }
if ((k2.borrow().count() == 0) || k1.text().is_empty()) { { let value = V::null(); image.shape2.store(&mut s3, 1, value, At(0, 6292, 6308))?; }
 }
return Ok(s3);
}

fn xsh_31_case_record_handed(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[16].clone(); let f1 = V::int(s0); let f2 = V::str(s1); let f3 = V::list(vec![V::int(s0)]); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
s3 = { let a0 = s3; let a1 = (2_i64); let prior = rt.enter_call(30, At(0, 6538, 6553)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
s3 = { let a0 = s3.clone(); let a1 = image.shape2.field(s3.borrow(), 4, At(0, 6577, 6588))?.int(); let prior = rt.enter_call(30, At(0, 6564, 6589)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
let mut s5 = s3.clone();
for mut s6 in [(1_i64), (2_i64)] { rt.poll(At(0, 6613, 6675))?; s3 = { let a0 = { let a0 = s3; let a1 = s6; let a2 = "moved"; let prior = rt.enter_call(26, At(0, 6648, 6666)); let result = xsh_26_moved(rt, image, a0, a1, a2); rt.leave_call(prior); result }?; let a1 = s6; let prior = rt.enter_call(30, At(0, 6642, 6673)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
 }
return Ok(V::list(vec![s4.clone(), s5, s3, { let a0 = s4.clone(); let a1 = (9_i64); let prior = rt.enter_call(30, At(0, 6701, 6716)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?]));
}

fn xsh_32_case_bytes(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s5 = V::list(vec![match byte_at(s1, s0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 6805, 6807))?), Some(value) => { let s3 = value; V::int(s3) } }, match byte_at(s1, rt.sub((0_i64), (1_i64), At(0, 6822, 6824))?) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 6829, 6831))?), Some(value) => { let s4 = value; V::int(s4) } }]);
if (match byte_at(s1, s0) { Some(value) => value, None => (-1_i64) } == (98_i64)) { { let item = V::int((1_i64)); rt.list_push(&mut s5, item); }
 }
if (match byte_at(s1, rt.add(s0, (1_i64), At(0, 6895, 6900))?) { Some(value) => value, None => (-1_i64) } != (44_i64)) { { let item = V::int((2_i64)); rt.list_push(&mut s5, item); }
 }
if ((match byte_at(s1, (0_i64)) { Some(value) => value, None => (-1_i64) } >= (97_i64)) && (match byte_at(s1, (0_i64)) { Some(value) => value, None => (-1_i64) } <= (98_i64))) { { let item = V::int((3_i64)); rt.list_push(&mut s5, item); }
 }
let mut s7 = rt.byte_slice(s1, (0_i64), (1_i64), At(0, 6998, 7019))?;
{ let value = V::list(vec![match ord(s7.text()) { None => V::int((0_i64)), Some(value) => { let s8 = value; V::int(s8) } }, match ord(s1) { None => V::int((0_i64)), Some(value) => { let s9 = value; V::int(s9) } }]); rt.list_extend(&mut s5, &value); }
return Ok(s5);
}

fn xsh_33_case_byte_overflow(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok(match byte_at(s1, rt.add(s0, (9223372036854775807_i64), At(0, 7144, 7167))?) { None => s0, Some(value) => { let s3 = value; s3 } });
}

fn xsh_34_case_division(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = rt.sub(rt.sub((0_i64), (9223372036854775807_i64), At(0, 7236, 7256))?, (1_i64), At(0, 7236, 7260))?;
if (s1 == "") { return Ok(rt.div(s3, rt.sub(s0, (1_i64), At(0, 7277, 7282))?, At(0, 7270, 7283))?);
 }
if (s1 == "ab") { return Ok(rt.rem(s3, s0, At(0, 7309, 7316))?);
 }
return Ok(rt.sub(rt.div(rt.add(rt.mul(s0, (7_i64), At(0, 7338, 7343))?, (3_i64), At(0, 7338, 7347))?, (2_i64), At(0, 7337, 7352))?, rt.rem(s0, rt.sub((s1.len() as i64), (8_i64), At(0, 7360, 7379))?, At(0, 7355, 7380))?, At(0, 7337, 7380))?);
}

fn xsh_35_case_regex(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<bool, Exit> {
let mut s3 = { let text = V::str(s1); rt.matches(image.constants[17].borrow(), text.text(), At(0, 7441, 7468))? };
return Ok((s3 || ((s0 > (1_i64)) && { let text = V::concat(&[s1, (rt.byte_slice("é", (0_i64), (0_i64), At(0, 7512, 7533))?).borrow().text()]); rt.matches(image.constants[18].borrow(), text.text(), At(0, 7489, 7534))? })));
}

fn xsh_36_case_numbers(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = match parse_int(({ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 7608, 7609))?; V::string(text) }).borrow().text()) { Some(value) => value, None => { return Ok(rt.sub((0_i64), (5_i64), At(0, 7638, 7640))?);
 unreachable!("a guard body that ends") } };
let mut s4 = match parse_int(s1) { Some(value) => value, None => { return Ok(s3);
 unreachable!("a guard body that ends") } };
return Ok(rt.add(s3, s4, At(0, 7704, 7717))?);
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
match present({ let a0 = s0; let a1 = s1; let prior = rt.enter_call(37, At(0, 7952, 7967)); let result = xsh_37_lookup(rt, image, a0, a1); rt.leave_call(prior); result }?) { Some(value) => { let mut s4 = value; s3 = V::concat(&[s4.text(), "."]);
 }, None => { if (s0 == (0_i64)) { s3 = { let value = image.constants[20].clone(); V::concat(&[s3.text(), value.text()]) };
 } else { s3 = { let value = V::str(s1); V::concat(&[s3.text(), value.text()]) };
 }
 } }
return Ok(s3);
}

fn xsh_39_case_from_end(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, ",");
let mut s4 = rt.from_end(s3.borrow(), 1, At(0, 8173, 8182))?.to_owned();
if (s0 < (2_i64)) { return Ok(s4);
 }
return Ok(V::concat(&[s4.text(), rt.from_end(s3.borrow(), 3, At(0, 8217, 8226))?.text()]));
}

fn xsh_40_case_decode(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let text = V::concat(&["\"", s1, (if (s0 == (2_i64)) { "" } else { "\"" })]); rt.decode(text.text(), At(0, 8295, 8354)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Ok(image.constants[21].clone());
 unreachable!("a guard body that ends") } } };
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.checks[0], At(0, 8404, 8422)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Ok(image.constants[22].clone());
 unreachable!("a guard body that ends") } } };
return Ok(s4);
}

fn xsh_41_case_decode_error(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let text = (if (s0 > (2_i64)) { { V::str(s1) } } else { { { let mut text = String::new(); text.push_str("["); let part = V::int(s0); rt.show(&mut text, &part, At(0, 8579, 8580))?; text.push_str("]"); V::string(text) } } }); rt.decode(text.text(), At(0, 8538, 8586)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 8538, 8587))) };
return Ok::<V, Exit>(match { let value = s3; rt.require(value, &image.checks[1], At(0, 8593, 8608)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 8593, 8609))) });
}

fn xsh_42_case_ranges(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s4 = { let mut items = Vec::new(); { let start = (1_i64); let end = rt.add(s0, (1_i64), At(0, 8705, 8710))?; let range = rt.range(start, end, At(0, 8696, 8711))?; for value in range { rt.poll(At(0, 8684, 8711))?; let mut s3 = value; let item = V::int(s3); items.push(item); } } V::list(items) };
{ let start = s0; let end = rt.sub(s0, (3_i64), At(0, 8736, 8741))?; let range = rt.range(start, end, At(0, 8727, 8742))?; for value in range { rt.poll(At(0, 8715, 8766))?; let mut s5 = value; { let item = V::int(rt.mul(s5, (10_i64), At(0, 8754, 8763))?); rt.list_push(&mut s4, item); }
 } }
{ let start = s0; let end = s0; let range = rt.range(start, end, At(0, 8782, 8793))?; for value in range { rt.poll(At(0, 8769, 8813))?; let mut s6 = value; { let item = V::int(s6); rt.list_push(&mut s4, item); }
 } }
{ let start = (0_i64); let end = count_chars(s1); let range = rt.range(start, end, At(0, 8828, 8856))?; for value in range { rt.poll(At(0, 8816, 8939))?; let mut s7 = value; if (s7 == (1_i64)) { continue;
 }
if (s7 > (3_i64)) { break;
 }
{ let item = V::int(rt.add(s7, (100_i64), At(0, 8924, 8934))?); rt.list_push(&mut s4, item); }
 } }
return Ok(s4);
}

fn xsh_43_case_range_ends(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (0_i64);
{ let start = rt.sub((9223372036854775807_i64), s0, At(0, 9035, 9058))?; let end = (9223372036854775807_i64); let range = rt.range(start, end, At(0, 9029, 9080))?; for value in range { rt.poll(At(0, 9017, 9120))?; let mut s4 = value; s3 = { let value = rt.sub(s4, (9223372036854775800_i64), At(0, 9092, 9118))?; rt.add(s3, value, At(0, 9083, 9118))? };
 } }
{ let start = rt.add(s3, (s1.len() as i64), At(0, 9141, 9164))?; let end = rt.sub(s3, (90_i64), At(0, 9166, 9176))?; let range = rt.range(start, end, At(0, 9135, 9177))?; for value in range { rt.poll(At(0, 9123, 9217))?; let mut s5 = value; if (s5 < s3) { break;
 }
s3 = { let value = (1_i64); rt.add(s3, value, At(0, 9205, 9215))? };
 } }
{ let start = rt.sub((0_i64), (9223372036854775807_i64), At(0, 9238, 9258))?; let end = (if (s0 > (3_i64)) { { (9223372036854775807_i64) } } else { { rt.sub((0_i64), (9223372036854775807_i64), At(0, 9300, 9323))? } }); let range = rt.range(start, end, At(0, 9232, 9326))?; for value in range { rt.poll(At(0, 9220, 9344))?; let mut s6 = value; s3 = { let value = s6; rt.add(s3, value, At(0, 9329, 9342))? };
 } }
return Ok(s3);
}

fn xsh_44_case_map_index(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = V::empty_map();
let mut s4 = V::empty_map();
{ let list = rt.split(s1, ","); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 9478, 9563))?; position += 1; let mut s5 = value; { let key = (s5.text().len() as i64); let value = V::int(s0); rt.int_map_store(&mut s3, key, value); }
{ let key = s0; let value = V::list(vec![s5.to_owned(), V::str(s1)]); rt.int_map_store(&mut s4, key, value); }
 } }
let mut s6 = rt.int_at(s4.borrow(), s0, At(0, 9576, 9585))?.to_owned();
return Ok(rt.add(rt.add(rt.add(rt.int_at(s3.borrow(), (1_i64), At(0, 9588, 9597))?.int(), s6.borrow().count(), At(0, 9588, 9609))?, count_chars(rt.list_at(rt.int_at(s4.borrow(), s0, At(0, 9612, 9621))?, (1_i64), At(0, 9612, 9624))?.text()), At(0, 9588, 9638))?, (if (s0 > (3_i64)) { { rt.int_at(s3.borrow(), s0, At(0, 9653, 9662))?.int() } } else { { (0_i64) } }), At(0, 9588, 9676))?);
}

fn xsh_45_case_join(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, ",");
let mut s5 = { let mut items = Vec::new(); { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 9772, 9789))?; position += 1; let mut s4 = value; if ((s4.text().len() as i64) > (40_i64)) { let item = s4.to_owned(); items.push(item); } } } V::list(items) };
return Ok(V::concat(&[(rt.join(s3.borrow(), image.constants[23].borrow(), At(0, 9817, 9832))?).borrow().text(), (rt.join(s3.borrow(), image.constants[24].borrow(), At(0, 9835, 9849))?).borrow().text(), (rt.join(s5.borrow(), (V::str(s1)).borrow(), At(0, 9852, 9867))?).borrow().text(), (rt.join((V::list(vec![{ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 9874, 9875))?; V::string(text) }, V::str(s1)])).borrow(), (V::str(s1)).borrow(), At(0, 9870, 9895))?).borrow().text()]));
}

fn xsh_46_case_constant_records(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[24].clone(); let f1 = V::empty_list(); let f2 = V::null(); image.shape3.record([f1, f2, f0]) };
let mut s4 = image.constants[25].clone();
{ let value = V::int(s0); image.shape3.store(&mut s4, 1, value, At(0, 10016, 10029))?; }
{ let item = V::int(s0); image.shape3.push(&mut s4, 0, item, At(0, 10031, 10045))?; }
let mut s5 = V::list(vec![image.constants[26].clone(), s4.clone(), s3.clone()]);
if text_in("a", s1) { { let item = image.constants[27].clone(); rt.list_push(&mut s5, item); }
 }
return Ok(s5);
}

fn xsh_49_case_record_field_order(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let f0 = V::int(rt.add(s0, (1_i64), At(0, 10997, 11002))?); let f1 = V::int(rt.add(rt.add(s0, (s1.len() as i64), At(0, 11010, 11029))?, (2_i64), At(0, 11010, 11033))?); image.shape4.record([f1, f0]) });
}

fn xsh_50_record_list_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
if (s0 < (0_i64)) { return Err::<V, Exit>(failure("negative item"));
 }
return Ok::<V, Exit>({ let f0 = V::str(s1); let f1 = V::bool((s0 == (0_i64))); let f2 = V::int(rt.add(s0, (1_i64), At(0, 11246, 11251))?); let f3 = V::int(rt.add(s0, (2_i64), At(0, 11259, 11264))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_51_case_record_direct_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok::<V, Exit>({ let mut items = Vec::new(); { let list = V::list(vec![V::int(s0), V::int((0_i64))]); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 11383, 11398))?; position += 1; let mut s3 = value.int(); let item = match { let a0 = s3; let a1 = s1; let prior = rt.enter_call(50, At(0, 11356, 11381)); let result = xsh_50_record_list_item(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 50, At(0, 11356, 11381))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11356, 11382))) }; items.push(item); } } V::list(items) });
}

fn xsh_52_record_mixed_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
if (s0 < (0_i64)) { return Err::<V, Exit>(failure("negative item"));
 }
return Ok::<V, Exit>({ let f0 = V::str(s1); let f1 = V::bool((s0 == (0_i64))); let f2 = V::int(rt.add(s0, (1_i64), At(0, 11545, 11550))?); let f3 = V::int(rt.add(s0, (2_i64), At(0, 11558, 11563))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_53_case_record_mixed_consumer(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let a0 = s0; let a1 = s1; let prior = rt.enter_call(52, At(0, 11728, 11754)); let result = xsh_52_record_mixed_item(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 52, At(0, 11728, 11754))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11728, 11755))) };
let mut s5 = { let mut items = Vec::new(); { let list = V::list(vec![V::int((0_i64)), V::int(s0)]); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 11798, 11813))?; position += 1; let mut s4 = value.int(); let item = match { let a0 = s4; let a1 = s1; let prior = rt.enter_call(52, At(0, 11770, 11796)); let result = xsh_52_record_mixed_item(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 52, At(0, 11770, 11796))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11770, 11797))) }; items.push(item); } } V::list(items) };
return Ok::<V, Exit>({ let f0 = V::int(image.shape5.field(s3.borrow(), 1, At(0, 11828, 11838))?.int()); let f1 = s5; image.shape6.record([f0, f1]) });
}

fn xsh_54_record_narrow(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
return Ok(s0.to_owned());
}

fn xsh_55_case_record_width(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = V::int(s0); let f1 = V::str(s1); image.shape7.record([f1, f0]) };
return Ok({ let a0 = s3.borrow(); let prior = rt.enter_call(54, At(0, 12049, 12069)); let result = xsh_54_record_narrow(rt, image, a0); rt.leave_call(prior); result }?);
}

fn xsh_56_long_list_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64, s2: &str) -> Result<V, Exit> {
if (s0 == rt.sub(s1, (1_i64), At(0, 12360, 12366))?) { return Err::<V, Exit>({ let s4 = image.constants[28].clone(); { let s5 = s1; raise("Case", "Case", "Failed", vec![("message", s4), ("code", V::int(s5))]) } });
 }
return Ok::<V, Exit>({ let f0 = V::str(s2); let f1 = V::bool((s1 == (0_i64))); let f2 = V::int(s1); let f3 = V::int(rt.add(s1, (1_i64), At(0, 12417, 12423))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_57_case_long_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(5); let item = match { let a0 = s0; let a1 = (0_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12506, 12532)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12506, 12532))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12506, 12533))) }; items.push(item); let item = match { let a0 = s0; let a1 = (1_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12535, 12561)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12535, 12561))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12535, 12562))) }; items.push(item); let item = match { let a0 = s0; let a1 = (2_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12564, 12590)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12564, 12590))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12564, 12591))) }; items.push(item); let item = match { let a0 = s0; let a1 = (3_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12599, 12625)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12599, 12625))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12599, 12626))) }; items.push(item); let item = match { let a0 = s0; let a1 = (4_i64); let a2 = s1; let prior = rt.enter_call(56, At(0, 12628, 12654)); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 56, At(0, 12628, 12654))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12628, 12655))) }; items.push(item); V::list(items) });
}

fn xsh_58_case_long_nested(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let mut items = Vec::with_capacity(5); let item = { let mut items = Vec::with_capacity(5); let item = V::int(s0); items.push(item); let item = V::int((0_i64)); items.push(item); let item = V::int((1_i64)); items.push(item); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((1_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); let item = V::int((4_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((4_i64)); items.push(item); let item = V::int((5_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((3_i64)); items.push(item); let item = V::int((4_i64)); items.push(item); let item = V::int((5_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((6_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::new(); { let start = (0_i64); let end = rt.rem((s1.len() as i64), (6_i64), At(0, 12953, 12972))?; let range = rt.range(start, end, At(0, 12944, 12973))?; for value in range { rt.poll(At(0, 12935, 12973))?; let mut s3 = value; let item = V::int(s3); items.push(item); } } V::list(items) }; items.push(item); V::list(items) });
}

fn xsh_59_case_long_record_snapshots(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let f0 = image.constants[29].clone(); let f1 = V::int(s0); let f2 = V::str(s1); let f3 = V::list(vec![V::int(s0)]); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
s3 = { let a0 = s3; let a1 = (2_i64); let prior = rt.enter_call(30, At(0, 13122, 13137)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
let mut s5 = s3.clone();
s3 = { let a0 = s3; let a1 = (3_i64); let prior = rt.enter_call(30, At(0, 13169, 13184)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?;
return Ok({ let mut items = Vec::with_capacity(6); let item = s4.clone(); items.push(item); let item = s5.clone(); items.push(item); let item = s3.clone(); items.push(item); let item = { let a0 = s4.clone(); let a1 = (9_i64); let prior = rt.enter_call(30, At(0, 13211, 13227)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = { let a0 = s5.clone(); let a1 = (10_i64); let prior = rt.enter_call(30, At(0, 13229, 13246)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = { let a0 = s3.clone(); let a1 = (11_i64); let prior = rt.enter_call(30, At(0, 13248, 13264)); let result = xsh_30_wound(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); V::list(items) });
}

fn xsh_60_case_list_shapes(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::empty_list();
let mut s4 = V::list(vec![V::int(s0), V::int((s1.len() as i64)), V::int((0_i64)), V::int((1_i64))]);
let mut s5 = image.constants[30].clone();
return Ok(V::list(vec![s3, s4, s5]));
}

fn xsh_61_long_word(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 13581, 13582))?; text.push_str(s1); V::string(text) });
}

fn xsh_62_case_long_checks_defaults(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let text = (if (s0 > (2_i64)) { { V::str(s1) } } else { { image.constants[33].clone() } }); rt.decode(text.text(), At(0, 13820, 13870)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 13820, 13871))) };
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.checks[2], At(0, 13888, 13906)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 13888, 13907))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(6); let item = { let a0 = (2_i64); let a1 = "default"; let prior = rt.enter_call(61, At(0, 13914, 13925)); let result = xsh_61_long_word(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = { let a0 = s0; let a1 = "default"; let prior = rt.enter_call(61, At(0, 13927, 13939)); let result = xsh_61_long_word(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = { let a0 = s0; let a1 = s1; let prior = rt.enter_call(61, At(0, 13941, 13966)); let result = xsh_61_long_word(rt, image, a0, a1); rt.leave_call(prior); result }?; items.push(item); let item = match image.constants[34].borrow().text_entry("a") { Some(value) => value.to_owned(), None => image.constants[24].clone() }; items.push(item); let item = s4; items.push(item); let item = V::str(s1); items.push(item); V::list(items) });
}

fn xsh_63_case_word_ops(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = rt.sub(rt.mul(s0, (9_i64), At(0, 14069, 14074))?, (4_i64), At(0, 14069, 14078))?;
let mut s4 = rt.add((s1.len() as i64), (7_i64), At(0, 14092, 14111))?;
let mut s5 = rt.word_sar((((s3 & s4) | rt.add(s0, (1_i64), At(0, 14154, 14159))?) ^ rt.word_shr(s3, (1_i64), At(0, 14170, 14186))?), (2_i64), At(0, 14126, 14199))?;
return Ok(rt.add(rt.word_shr(rt.word_shl(s5, (3_i64), At(0, 14202, 14219))?, (1_i64), At(0, 14202, 14231))?, (rt.word_sar(rt.sub(s0, (3_i64), At(0, 14235, 14240))?, (4_i64), At(0, 14234, 14253))? & rt.sub((0_i64), (1_i64), At(0, 14263, 14265))?), At(0, 14202, 14266))?);
}

fn xsh_64_case_word_shift_count(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if (s1 == "") { { s0 } } else { { (2_i64) } });
return Ok((rt.word_shl(rt.mul(s0, (3_i64), At(0, 14373, 14378))?, s3, At(0, 14372, 14395))? ^ rt.word_shr(rt.add(s0, (1_i64), At(0, 14406, 14411))?, s3, At(0, 14405, 14428))?));
}

fn xsh_65_case_bytes_reads(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = (s1.len() as i64);
let mut s7 = V::list(vec![V::int(image.constants[35].borrow().count()), match rt.byte_at(image.constants[35].borrow(), s0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 14580, 14582))?), Some(value) => { let s4 = value; V::int(s4) } }, match rt.byte_at(image.constants[35].borrow(), rt.sub((0_i64), (1_i64), At(0, 14605, 14607))?) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 14612, 14614))?), Some(value) => { let s5 = value; V::int(s5) } }, match rt.byte_at(image.constants[35].borrow(), (40_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 14644, 14646))?), Some(value) => { let s6 = value; V::int(s6) } }]);
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), s0) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 14697, 14699))?), Some(value) => { let s8 = value; V::int(s8) } }, match rt.bytes_read_be(image.constants[35].borrow(), (4_i64), s0) { None => V::int(rt.sub((0_i64), (5_i64), At(0, 14738, 14740))?), Some(value) => { let s9 = value; V::int(s9) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (8_i64), (1_i64)) { None => V::int(rt.sub((0_i64), (6_i64), At(0, 14791, 14793))?), Some(value) => { let s10 = value; V::int(s10) } }, match rt.bytes_read_be(image.constants[35].borrow(), (8_i64), (1_i64)) { None => V::int(rt.sub((0_i64), (7_i64), At(0, 14832, 14834))?), Some(value) => { let s11 = value; V::int(s11) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (2_i64), (2_i64)) { None => V::int(rt.sub((0_i64), (8_i64), At(0, 14885, 14887))?), Some(value) => { let s12 = value; V::int(s12) } }, match rt.bytes_read_le(image.constants[35].borrow(), (3_i64), (2_i64)) { None => V::int(rt.sub((0_i64), (9_i64), At(0, 14926, 14928))?), Some(value) => { let s13 = value; V::int(s13) } }, match rt.bytes_read_le(image.constants[35].borrow(), (1_i64), (40_i64)) { None => V::int(rt.sub((0_i64), (10_i64), At(0, 14968, 14971))?), Some(value) => { let s14 = value; V::int(s14) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), rt.add(s0, s3, At(0, 15016, 15024))?) { None => V::int(rt.sub((0_i64), (11_i64), At(0, 15029, 15032))?), Some(value) => { let s15 = value; V::int(s15) } }, match rt.bytes_read_be(image.constants[35].borrow(), (2_i64), s3) { None => V::int(rt.sub((0_i64), (12_i64), At(0, 15074, 15077))?), Some(value) => { let s16 = value; V::int(s16) } }]); rt.list_extend(&mut s7, &value); }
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
{ let bytes = image.constants[35].borrow(); for byte in bytes.bytes() { rt.poll(At(0, 15445, 15543))?; let mut s6 = *byte as i64; if (s5 < s3) { s4 = { let value = rt.mul(s6, rt.add(s5, (1_i64), At(0, 15512, 15521))?, At(0, 15504, 15522))?; rt.add(s4, value, At(0, 15495, 15522))? };
 }
s5 = { let value = (1_i64); rt.add(s5, value, At(0, 15529, 15540))? };
 } }
return Ok(rt.add(s4, s5, At(0, 15546, 15559))?);
}

fn xsh_67_case_bytes_pack(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = (if (s1 == "") { { image.constants[36].clone() } } else { { image.constants[37].clone() } });
let mut s4 = match rt.bytes_pack_le(s0, (8_i64), At(0, 15695, 15714)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 15695, 15715))) };
let mut s5 = match rt.bytes_pack_be(s0, (4_i64), At(0, 15728, 15747)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 15728, 15748))) };
let mut s6 = match { let endian = s3.clone(); rt.bytes_pack_signed(s0, (8_i64), endian.text(), At(0, 15764, 15794)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 15764, 15795))) };
let mut s7 = match { let endian = image.constants[37].clone(); rt.bytes_pack_signed(s0, (4_i64), endian.text(), At(0, 15815, 15845)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 15815, 15846))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(10); let item = V::int(s4.borrow().count()); items.push(item); let item = V::int(s5.borrow().count()); items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = V::int(s7.borrow().count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 15927, 15929))?), Some(value) => { let s8 = value; V::int(s8) } }; items.push(item); let item = match rt.byte_at(s5.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 15949, 15951))?), Some(value) => { let s9 = value; V::int(s9) } }; items.push(item); let item = match rt.byte_at(s4.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 15978, 15980))?), Some(value) => { let s10 = value; V::int(s10) } }; items.push(item); let item = match rt.byte_at(s6.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 16003, 16005))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s7.borrow(), (3_i64)) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 16032, 16034))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); let item = match rt.bytes_read_le(s4.borrow(), (8_i64), (0_i64)) { None => V::int(rt.sub((0_i64), (5_i64), At(0, 16065, 16067))?), Some(value) => { let s13 = value; V::int(s13) } }; items.push(item); V::list(items) });
}

fn xsh_68_case_bytes_pack_errors(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match rt.bytes_pack_le(s0, (3_i64), At(0, 16151, 16170)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[38].clone() } };
let mut s4 = match rt.bytes_pack_be(s0, (4_i64), At(0, 16197, 16216)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[39].clone() } };
let mut s5 = (if (s1 == "") { { image.constants[40].clone() } } else { { V::str(s1) } });
let mut s6 = match { let endian = s5.clone(); rt.bytes_pack_signed(s0, (4_i64), endian.text(), At(0, 16302, 16332)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[41].clone() } };
return Ok({ let mut items = Vec::with_capacity(6); let item = V::int(s3.borrow().count()); items.push(item); let item = V::int(s4.borrow().count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 16396, 16398))?), Some(value) => { let s7 = value; V::int(s7) } }; items.push(item); let item = match rt.byte_at(s4.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 16421, 16423))?), Some(value) => { let s8 = value; V::int(s8) } }; items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = match rt.byte_at(s6.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 16460, 16462))?), Some(value) => { let s9 = value; V::int(s9) } }; items.push(item); V::list(items) });
}

fn xsh_69_error_make(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok(error_value("Case", "Case", "Failed", vec![("message", V::str(s1)), ("code", V::int(s0))]));
}

fn xsh_70_case_error_raised(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Err::<i64, Exit>({ let error = { let a0 = rt.add(s0, (1_i64), At(0, 16625, 16630))?; let a1 = s1; let prior = rt.enter_call(69, At(0, 16614, 16637)); let result = xsh_69_error_make(rt, image, a0, a1); rt.leave_call(prior); result }?; raise_value(error) });
}

fn xsh_71_case_error_branch(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
if (s0 < (0_i64)) { return Err::<i64, Exit>({ let s3 = V::str(s1); { let s4 = s0; raise("Case", "Case", "Failed", vec![("message", s3), ("code", V::int(s4))]) } });
 } else { return Ok::<i64, Exit>(rt.mul(s0, (2_i64), At(0, 16767, 16772))?);
 }
unreachable!("a body without a value")
}

fn xsh_72_case_error_fallback(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = match { let a0 = s0; let a1 = s1; let prior = rt.enter_call(70, At(0, 16846, 16872)); let result = xsh_70_case_error_raised(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 70, At(0, 16846, 16872))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; rt.sub((0_i64), (7_i64), At(0, 16876, 16878))? } };
let mut s4 = match { let a0 = s0; let a1 = s1; let prior = rt.enter_call(71, At(0, 16894, 16920)); let result = xsh_71_case_error_branch(rt, image, a0, a1); rt.leave_call(prior); result.map_err(|exit| rt.left(exit, 71, At(0, 16894, 16920))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; rt.sub((0_i64), (9_i64), At(0, 16924, 16926))? } };
return Ok(rt.add(s3, s4, At(0, 16929, 16943))?);
}

fn xsh_73_case_discard_comp(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = { let mut items = Vec::new(); { let start = (0_i64); let end = (6_i64); let range = rt.range(start, end, At(0, 17036, 17044))?; for _ in range { rt.poll(At(0, 17027, 17044))?; let item = V::int(s0); items.push(item); } } V::list(items) };
let mut s4 = { let mut items = Vec::new(); { let bytes = image.constants[35].borrow(); for _ in bytes.bytes() { rt.poll(At(0, 17081, 17102))?; let item = V::int((s1.len() as i64)); items.push(item); } } V::list(items) };
let mut s6 = { let mut items = Vec::new(); { let start = (0_i64); let end = (10_i64); let range = rt.range(start, end, At(0, 17141, 17150))?; for value in range { rt.poll(At(0, 17128, 17150))?; let mut s5 = value; if (rt.rem(s5, (2_i64), At(0, 17154, 17163))? == (1_i64)) { let item = V::int(s5); items.push(item); } } } V::list(items) };
let mut s8 = { let mut items = Vec::new(); { let list = image.constants[42].borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 17191, 17213))?; position += 1; let mut s7 = value.int(); let item = V::int(s7); items.push(item); } } V::list(items) };
return Ok(V::list(vec![s3, s4, s6, s8]));
}

fn xsh_74_case_bytes_module(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::bytes(s1.as_bytes());
let mut s4 = rt.bytes_concat((V::list(vec![s3.clone(), image.constants[43].clone(), V::bytes("xy".as_bytes())])).borrow(), At(0, 17376, 17430))?;
let mut s5 = match rt.bytes_zero(rt.add(s0, (2_i64), At(0, 17456, 17461))?, At(0, 17445, 17462)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 17445, 17463))) };
let mut s6 = match rt.bytes_from_ints((V::list(vec![V::int((65_i64)), V::int((66_i64)), V::int(s0), V::int((255_i64))])).borrow(), At(0, 17477, 17510)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 17477, 17511))) };
let mut s8 = match rt.bytes_with(s4.borrow(), (1_i64), image.constants[44].borrow(), At(0, 17528, 17562)) { None => image.constants[38].clone(), Some(value) => { let s7 = value; s7.clone() } };
let mut s10 = match rt.bytes_with(s4.borrow(), (100_i64), image.constants[44].borrow(), At(0, 17589, 17625)) { None => image.constants[45].clone(), Some(value) => { let s9 = value; s9.clone() } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(10); let item = V::int(s3.borrow().count()); items.push(item); let item = V::int(s4.borrow().count()); items.push(item); let item = V::int(s5.borrow().count()); items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = V::int(s8.borrow().count()); items.push(item); let item = V::int(s10.borrow().count()); items.push(item); let item = match rt.byte_at(s8.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 17756, 17758))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s8.borrow(), (1_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 17782, 17784))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); let item = match rt.byte_at(s8.borrow(), (2_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 17808, 17810))?), Some(value) => { let s13 = value; V::int(s13) } }; items.push(item); let item = match rt.byte_at(s6.borrow(), (2_i64)) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 17831, 17833))?), Some(value) => { let s14 = value; V::int(s14) } }; items.push(item); V::list(items) });
}

fn xsh_75_case_bytes_module_errors(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = match rt.bytes_zero(rt.sub(s0, (s1.len() as i64), At(0, 17936, 17955))?, At(0, 17925, 17956)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[46].clone() } };
let mut s4 = match rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((256_i64))])).borrow(), At(0, 17981, 18006)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[47].clone() } };
let mut s5 = match rt.bytes_from_ints((V::list(vec![V::int(s0), V::int(rt.sub((0_i64), (1_i64), At(0, 18056, 18058))?)])).borrow(), At(0, 18036, 18060)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[48].clone() } };
let mut s6 = rt.bytes_concat((V::empty_list()).borrow(), At(0, 18090, 18106))?;
return Ok(V::list(vec![V::int(s3.borrow().count()), V::int(s4.borrow().count()), V::int(s5.borrow().count()), V::int(s6.borrow().count())]));
}

fn xsh_76_byte_shift(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64) -> Result<i64, Exit> {
return Ok((rt.word_shr(s0, rt.mul(s1, (8_i64), At(0, 18255, 18264))?, At(0, 18240, 18265))? & (255_i64)));
}

fn xsh_77_byte_width(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
if (s0 < (0_i64)) { return Ok((1_i64));
 } else { return Ok((2_i64));
 }
unreachable!("a body without a value")
}

fn xsh_78_case_bytes_computed(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s4 = match { let a0 = { let mut items = Vec::new(); { let start = (0_i64); let end = (4_i64); let range = rt.range(start, end, At(0, 18574, 18582))?; for value in range { rt.poll(At(0, 18561, 18582))?; let mut s3 = value; let item = V::int({ let a0 = s0; let a1 = s3; let prior = rt.enter_call(76, At(0, 18540, 18560)); let result = xsh_76_byte_shift(rt, image, a0, a1); rt.leave_call(prior); result }?); items.push(item); } } V::list(items) }; rt.bytes_from_ints(a0.borrow(), At(0, 18523, 18584)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[49].clone() } };
let mut s6 = { let a0 = { let mut items = Vec::new(); { let start = (0_i64); let end = (2_i64); let range = rt.range(start, end, At(0, 18670, 18678))?; for value in range { rt.poll(At(0, 18657, 18678))?; let mut s5 = value; let item = match rt.bytes_pack_le(rt.add(s0, s5, At(0, 18635, 18644))?, (2_i64), At(0, 18621, 18648)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[50].clone() } }; items.push(item); } } V::list(items) }; rt.bytes_concat(a0.borrow(), At(0, 18607, 18680))? };
let mut s7 = match { let a0 = { let left = { let a0 = s0; let prior = rt.enter_call(77, At(0, 18707, 18720)); let result = xsh_77_byte_width(rt, image, a0); rt.leave_call(prior); result }?; let right = (1_i64); rt.add(left, right, At(0, 18707, 18724))? }; rt.bytes_zero(a0, At(0, 18696, 18725)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 18696, 18726))) };
let mut s9 = match { let a0 = s6.clone(); let a1 = { let left = { let a0 = s0; let prior = rt.enter_call(77, At(0, 18768, 18781)); let result = xsh_77_byte_width(rt, image, a0); rt.leave_call(prior); result }?; let right = (1_i64); rt.sub(left, right, At(0, 18768, 18785))? }; let a2 = match rt.bytes_pack_le((1_i64), (1_i64), At(0, 18787, 18806)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[49].clone() } }; rt.bytes_with(a0.borrow(), a1, a2.borrow(), At(0, 18743, 18814)) } { None => image.constants[49].clone(), Some(value) => { let s8 = value; s8.clone() } };
let mut s11 = match { let a0 = s6.clone(); let a1 = { let a0 = s0; let prior = rt.enter_call(77, At(0, 18857, 18870)); let result = xsh_77_byte_width(rt, image, a0); rt.leave_call(prior); result }?; let a2 = { let a0 = s0; let prior = rt.enter_call(77, At(0, 18872, 18885)); let result = xsh_77_byte_width(rt, image, a0); rt.leave_call(prior); result }?; rt.bytes_read_le(a0.borrow(), a1, a2) } { None => rt.sub((0_i64), (1_i64), At(0, 18890, 18892))?, Some(value) => { let s10 = value; s10 } };
let mut s12 = (if (s1 == "") { { image.constants[36].clone() } } else { { image.constants[37].clone() } });
let mut s13 = match { let a0 = s0; let a1 = { let a0 = s0; let prior = rt.enter_call(77, At(0, 18985, 18998)); let result = xsh_77_byte_width(rt, image, a0); rt.leave_call(prior); result }?; let a2 = s12.clone(); rt.bytes_pack_signed(a0, a1, a2.text(), At(0, 18964, 19006)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[49].clone() } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(8); let item = V::int(s4.borrow().count()); items.push(item); let item = V::int(s6.borrow().count()); items.push(item); let item = V::int(s7.borrow().count()); items.push(item); let item = V::int(s9.borrow().count()); items.push(item); let item = V::int(s11); items.push(item); let item = V::int(s13.borrow().count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 19118, 19120))?), Some(value) => { let s14 = value; V::int(s14) } }; items.push(item); let item = match rt.byte_at(s9.borrow(), (1_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 19144, 19146))?), Some(value) => { let s15 = value; V::int(s15) } }; items.push(item); V::list(items) });
}

fn xsh_79_case_result_patterns(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s4 = { let subject = rt.parse_int_result(s1, At(0, 19356, 19372)); match subject.borrow().result_ok(false) { Some(value) => { let mut s3 = value.borrow().int(); { s3 } }, None => { { rt.sub((0_i64), (1_i64), At(0, 19390, 19392))? } } } };
let mut s6 = { let subject = { let result = { let endian = image.constants[36].clone(); rt.bytes_pack_signed(s0, (2_i64), endian.text(), At(0, 19428, 19461)) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s5 = value; { s5.borrow().count() } }, None => { { rt.sub((0_i64), (7_i64), At(0, 19484, 19486))? } } } };
let mut s7 = rt.sub((0_i64), (8_i64), At(0, 19505, 19507))?;
{ let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((300_i64))])).borrow(), At(0, 19528, 19553)); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s8 = value; s7 = s8.borrow().count();
 }, None => {  } } }
let mut s10 = { let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(rt.add(s0, (1_i64), At(0, 19635, 19640))?), V::int((2_i64))])).borrow(), At(0, 19618, 19645)); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s9 = value; { s9.borrow().count() } }, None => { { rt.sub((0_i64), (9_i64), At(0, 19668, 19670))? } } } };
let mut s13 = match present(match rt.bytes_with(image.constants[51].borrow(), (1_i64), image.constants[52].borrow(), At(0, 19687, 19722)) { None => V::null(), Some(value) => { let s11 = value; V::optional(rt.byte_at(s11.borrow(), (1_i64))) } }) { None => rt.sub((0_i64), (10_i64), At(0, 19738, 19741))?, Some(value) => { let s12 = value.borrow().int(); s12 } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(5); let item = V::int(s4); items.push(item); let item = V::int(s6); items.push(item); let item = V::int(s7); items.push(item); let item = V::int(s10); items.push(item); let item = V::int(s13); items.push(item); V::list(items) });
}

fn xsh_80_case_result_propagate(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return { let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((200_i64))])).borrow(), At(0, 19877, 19902)); rt.settle(result)? }; if let Some(value) = subject.borrow().result_ok(false) { let mut s3 = value; { Ok::<V, Exit>(V::list(vec![V::int(s3.borrow().count()), V::int((s1.len() as i64))])) } } else if let Some(value) = subject.borrow().result_err(false) { let mut s4 = value; { Err::<V, Exit>({ let error = s4; raise_value(error) }) } } else { unreachable!("a match that names every variant") } };
}

fn xsh_81_case_result_statements(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s5 = { let subject = { let result = { let endian = image.constants[36].clone(); rt.bytes_pack_signed(s0, (2_i64), endian.text(), At(0, 20089, 20122)) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s3 = value; { V::list(vec![V::int(s3.borrow().count()), match rt.byte_at(s3.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 20157, 20159))?), Some(value) => { let s4 = value; V::int(s4) } }]) } }, None => { { V::list(vec![V::int(rt.sub((0_i64), (1_i64), At(0, 20171, 20173))?)]) } } } };
{ let subject = rt.parse_int_result(s1, At(0, 20198, 20214)); match subject.borrow().result_ok(false) { Some(value) => { let mut s6 = value.borrow().int(); { let item = V::int(rt.mul(s6, (2_i64), At(0, 20229, 20238))?); rt.list_push(&mut s5, item); }
 }, None => { { let item = V::int(rt.sub((0_i64), (2_i64), At(0, 20263, 20265))?); rt.list_push(&mut s5, item); }
 } } }
{ let subject = V::int(s0); if same(subject.borrow(), (V::int((0_i64))).borrow()) { { let item = V::int((100_i64)); rt.list_push(&mut s5, item); }
 } else if same(subject.borrow(), (V::int((1_i64))).borrow()) { { let item = V::int((200_i64)); rt.list_push(&mut s5, item); }
 } else { { let item = V::int(rt.add((300_i64), s0, At(0, 20347, 20354))?); rt.list_push(&mut s5, item); }
 } }
return Ok(s5);
}

fn xsh_82_case_for_enumerate(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s4 = { let mut items = Vec::new(); { let start = (0_i64); let end = (4_i64); let range = rt.range(start, end, At(0, 20514, 20522))?; for value in range { rt.poll(At(0, 20501, 20522))?; let mut s3 = value; let item = { let f0 = V::str(s1); let f1 = V::int(rt.add(s0, s3, At(0, 20490, 20499))?); image.shape8.record([f1, f0]) }; items.push(item); } } V::list(items) };
let mut s5 = V::list(vec![V::int(s0)]);
{ let list = s4.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 20542, 20620))?; let mut s6 = position; position += 1; let mut s7 = value.to_owned(); { let item = V::int(rt.add(rt.mul(s6, image.shape8.field(s7.borrow(), 0, At(0, 20587, 20593))?.int(), At(0, 20579, 20593))?, (image.shape8.field(s7.borrow(), 1, At(0, 20596, 20604))?.text().len() as i64), At(0, 20579, 20615))?); rt.list_push(&mut s5, item); }
 } }
{ let list = image.constants[53].borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 20623, 20697))?; let mut s8 = position; position += 1; let mut s9 = value.to_owned(); { let item = V::int(rt.add(s8, (s9.text().len() as i64), At(0, 20669, 20692))?); rt.list_push(&mut s5, item); }
 } }
return Ok(s5);
}

fn xsh_83_case_for_enumerate_break(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (s1.len() as i64);
{ let list = V::list(vec![V::int(s0), V::int(rt.add(s0, (1_i64), At(0, 20821, 20826))?), V::int(rt.add(s0, (2_i64), At(0, 20828, 20833))?), V::int(rt.add(s0, (3_i64), At(0, 20835, 20840))?)]); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 20797, 20903))?; let mut s4 = position; position += 1; let mut s5 = value.int(); if (s4 == (2_i64)) { continue;
 }
s3 = { let value = rt.mul(s4, s5, At(0, 20886, 20899))?; rt.add(s3, value, At(0, 20877, 20900))? };
 } }
{ let list = image.constants[54].borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 20906, 20997))?; let mut s6 = position; position += 1; let mut s7 = value.int(); if (s6 == (1_i64)) { break;
 }
s3 = { let value = rt.add(s6, s7, At(0, 20980, 20993))?; rt.add(s3, value, At(0, 20971, 20994))? };
 } }
return Ok(s3);
}

fn xsh_84_case_for_map(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::list(vec![V::int(s0), V::int((s1.len() as i64))]);
{ let entries = rt.map_entries(image.constants[55].borrow()); for (key, value) in entries { rt.poll(At(0, 21096, 21180))?; let mut s4 = key; let mut s5 = value.borrow().int(); { let item = V::int(rt.add(rt.add(rt.mul((s4.text().len() as i64), (100_i64), At(0, 21143, 21163))?, s5, At(0, 21143, 21171))?, s0, At(0, 21143, 21175))?); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[56].borrow()); for (key, value) in entries { rt.poll(At(0, 21183, 21266))?; let mut s6 = key; let mut s7 = value.borrow().int(); { let item = V::int(rt.add(rt.mul(s7, (1000_i64), At(0, 21232, 21244))?, (s6.text().len() as i64), At(0, 21232, 21261))?); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[57].borrow()); for (key, value) in entries { rt.poll(At(0, 21269, 21338))?; let mut s8 = key;  { let item = V::int((s8.text().len() as i64)); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[58].borrow()); for (key, value) in entries { rt.poll(At(0, 21341, 21403))?;  let mut s9 = value.borrow().int(); { let item = V::int(s9); rt.list_push(&mut s3, item); }
 } }
return Ok(s3);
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
    Native { index: 67, name: "case_bytes_pack", depth: 1, fallible: true, run: |rt, image, args| xsh_67_case_bytes_pack(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 68, name: "case_bytes_pack_errors", depth: 1, fallible: false, run: |rt, image, args| xsh_68_case_bytes_pack_errors(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 69, name: "error_make", depth: 1, fallible: false, run: |rt, image, args| xsh_69_error_make(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 70, name: "case_error_raised", depth: 2, fallible: true, run: |rt, image, args| xsh_70_case_error_raised(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 71, name: "case_error_branch", depth: 1, fallible: true, run: |rt, image, args| xsh_71_case_error_branch(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 72, name: "case_error_fallback", depth: 3, fallible: false, run: |rt, image, args| xsh_72_case_error_fallback(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 73, name: "case_discard_comp", depth: 1, fallible: false, run: |rt, image, args| xsh_73_case_discard_comp(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 74, name: "case_bytes_module", depth: 1, fallible: true, run: |rt, image, args| xsh_74_case_bytes_module(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 75, name: "case_bytes_module_errors", depth: 1, fallible: false, run: |rt, image, args| xsh_75_case_bytes_module_errors(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 76, name: "byte_shift", depth: 1, fallible: false, run: |rt, image, args| xsh_76_byte_shift(rt, image, args.at(0).int(), args.at(1).int()).map(V::int) },
    Native { index: 77, name: "byte_width", depth: 1, fallible: false, run: |rt, image, args| xsh_77_byte_width(rt, image, args.at(0).int()).map(V::int) },
    Native { index: 78, name: "case_bytes_computed", depth: 2, fallible: true, run: |rt, image, args| xsh_78_case_bytes_computed(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 79, name: "case_result_patterns", depth: 1, fallible: true, run: |rt, image, args| xsh_79_case_result_patterns(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 80, name: "case_result_propagate", depth: 1, fallible: true, run: |rt, image, args| xsh_80_case_result_propagate(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 81, name: "case_result_statements", depth: 1, fallible: false, run: |rt, image, args| xsh_81_case_result_statements(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 82, name: "case_for_enumerate", depth: 1, fallible: false, run: |rt, image, args| xsh_82_case_for_enumerate(rt, image, args.at(0).int(), args.at(1).text()) },
    Native { index: 83, name: "case_for_enumerate_break", depth: 1, fallible: false, run: |rt, image, args| xsh_83_case_for_enumerate_break(rt, image, args.at(0).int(), args.at(1).text()).map(V::int) },
    Native { index: 84, name: "case_for_map", depth: 1, fallible: false, run: |rt, image, args| xsh_84_case_for_map(rt, image, args.at(0).int(), args.at(1).text()) },
];
