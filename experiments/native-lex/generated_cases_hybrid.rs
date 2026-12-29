use xsh::native_lex::{
    At, Boundary, BoundaryReturn, CallSite, Exit, Native, R, Requirement, Runtime, Shape, V, byte_at, count_chars, error_value, failure, find,
    ord, parse_int, present, raise, raise_value, same, text_in, unwrap,
};

const BOUNDARIES_123: &[Boundary] = &[
    Boundary { target: 122, arity: 1, returns: BoundaryReturn::Plain, effects: 0 },
];

const BOUNDARIES_125: &[Boundary] = &[
    Boundary { target: 124, arity: 1, returns: BoundaryReturn::Plain, effects: 0 },
];

const BOUNDARIES_126: &[Boundary] = &[
    Boundary { target: 124, arity: 1, returns: BoundaryReturn::Plain, effects: 0 },
];

const BOUNDARIES_129: &[Boundary] = &[
    Boundary { target: 128, arity: 2, returns: BoundaryReturn::Result, effects: 0 },
];

const BOUNDARIES_130: &[Boundary] = &[
    Boundary { target: 128, arity: 2, returns: BoundaryReturn::Result, effects: 0 },
];

const BOUNDARIES_132: &[Boundary] = &[
    Boundary { target: 131, arity: 2, returns: BoundaryReturn::Result, effects: 0 },
];

const BOUNDARIES_134: &[Boundary] = &[
    Boundary { target: 133, arity: 2, returns: BoundaryReturn::Plain, effects: 0 },
];

const BOUNDARIES_137: &[Boundary] = &[
    Boundary { target: 136, arity: 2, returns: BoundaryReturn::Result, effects: 32 },
];

pub struct Image {
    shape0: Shape<5>,
    shape1: Shape<2>,
    shape2: Shape<5>,
    shape3: Shape<3>,
    shape4: Shape<2>,
    shape5: Shape<4>,
    shape6: Shape<2>,
    shape7: Shape<2>,
    shape8: Shape<5>,
    shape9: Shape<2>,
    shape10: Shape<2>,
    shape11: Shape<3>,
    shape12: Shape<6>,
    shape13: Shape<3>,
    shape14: Shape<3>,
    shape15: Shape<3>,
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
        let shape8 = rt.shape(["byte", "equal", "left", "line", "right"]);
        let shape9 = rt.shape(["offset", "value"]);
        let shape10 = rt.shape(["at", "name"]);
        let shape11 = rt.shape(["items", "name", "start"]);
        let shape12 = rt.shape(["choice", "count", "flags", "items", "label", "note"]);
        let shape13 = rt.shape(["leaf", "name", "scores"]);
        let shape14 = rt.shape(["count", "items", "labels"]);
        let shape15 = rt.shape(["codes", "flags", "rows"]);
        let mut constants = Vec::with_capacity(151);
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
        constants.push(V::empty_list());
        constants.push(V::str("x"));
        constants.push(rt.prepared(79, 2097)?);
        constants.push(rt.prepared(80, 2151)?);
        constants.push(rt.prepared(80, 2164)?);
        constants.push(rt.prepared(82, 2197)?);
        constants.push(rt.prepared(82, 2232)?);
        constants.push(rt.prepared(83, 2243)?);
        constants.push(rt.prepared(84, 2276)?);
        constants.push(V::str("zz"));
        constants.push(V::bytes(&[99, 100]));
        constants.push(V::bytes(&[97, 98]));
        constants.push(V::list(vec![V::int(10_i64), V::int(20_i64), V::int(30_i64)]));
        constants.push(V::bytes(&[97, 98, 99, 100, 101, 102]));
        constants.push(rt.prepared(88, 2328)?);
        constants.push(rt.prepared(88, 2339)?);
        constants.push(V::list(vec![V::int(1_i64), V::int(2_i64), V::int(3_i64)]));
        constants.push(V::list(vec![V::int(1_i64), V::int(2_i64), V::int(3_i64), V::int(4_i64), V::int(5_i64), V::int(6_i64), V::int(7_i64), V::int(8_i64), V::int(9_i64), V::int(10_i64), V::int(11_i64), V::int(12_i64), V::int(13_i64), V::int(14_i64), V::int(15_i64), V::int(16_i64), V::int(17_i64), V::int(18_i64), V::int(19_i64), V::int(20_i64), V::int(21_i64), V::int(22_i64), V::int(23_i64), V::int(24_i64), V::int(25_i64), V::int(26_i64), V::int(27_i64), V::int(28_i64), V::int(29_i64)]));
        constants.push(V::bytes(&[88, 89]));
        constants.push(V::bytes(&[]));
        constants.push(V::str("missing"));
        constants.push(V::str("fixed"));
        constants.push(V::list(vec![V::int(0_i64), V::int(1_i64), V::int(2_i64), V::int(3_i64)]));
        constants.push(V::list(vec![V::empty_list(), V::list(vec![V::int(1_i64)])]));
        constants.push(V::list(vec![V::int(4_i64), V::int(5_i64)]));
        constants.push(rt.prepared(93, 2809)?);
        constants.push(V::bytes(&[97, 98, 99]));
        constants.push(V::bytes(&[97, 98, 100]));
        constants.push(V::bytes(&[0]));
        constants.push(V::list(vec![shape9.record([V::int(1_i64), V::int(10_i64)]), shape9.record([V::int(5_i64), V::int(50_i64)])]));
        constants.push(V::list(vec![shape9.record([V::int(2_i64), V::int(20_i64)])]));
        constants.push(V::str("b"));
        constants.push(V::str("a"));
        constants.push(V::str("c"));
        constants.push(V::list(vec![V::int(3_i64), V::int(1_i64), V::int(2_i64)]));
        constants.push(V::list(vec![V::int(2_i64), V::int(0_i64), V::int(1_i64)]));
        constants.push(V::list(vec![V::int(3_i64), V::int(1_i64), V::int(2_i64), V::int(1_i64)]));
        constants.push(V::str("negative"));
        constants.push(V::str("five"));
        constants.push(V::str("p"));
        constants.push(V::str("m"));
        constants.push(V::list(vec![V::int(7_i64)]));
        constants.push(V::list(vec![V::int(3_i64), V::int(4_i64)]));
        constants.push(V::list(vec![V::list(vec![V::bool(false), V::bool(false)]), V::list(vec![V::bool(false), V::bool(true)])]));
        constants.push(V::str("bool"));
        constants.push(V::str("char"));
        constants.push(V::str("i64"));
        constants.push(V::str("stuck"));
        constants.push(V::list(vec![V::str("c")]));
        constants.push(V::list(vec![V::int(99_i64)]));
        constants.push(rt.prepared(111, 3700)?);
        constants.push(rt.prepared(111, 3703)?);
        constants.push(rt.prepared(111, 3715)?);
        constants.push(V::str("diff"));
        constants.push(rt.prepared(111, 3725)?);
        constants.push(V::bytes(&[120]));
        constants.push(V::bytes(&[97, 98, 99, 100]));
        constants.push(V::list(vec![V::str("ab"), V::str("cd")]));
        constants.push(V::list(vec![V::int(5_i64), V::int(6_i64), V::int(7_i64), V::int(8_i64)]));
        constants.push(rt.prepared(120, 4105)?);
        constants.push(rt.prepared(120, 4117)?);
        constants.push(rt.prepared(120, 4127)?);
        constants.push(rt.prepared(120, 4133)?);
        constants.push(V::bytes(&[100, 101, 102]));
        constants.push(V::bytes(&[122, 122]));
        constants.push(rt.prepared(121, 4290)?);
        constants.push(rt.prepared(121, 4299)?);
        constants.push(rt.prepared(121, 4339)?);
        constants.push(V::str("kept"));
        constants.push(V::str("later"));
        constants.push(shape12.record([rt.prepared(139, 4649)?, V::int(3_i64), V::empty_map(), V::empty_list(), V::str("f"), V::null()]));
        constants.push(V::empty_map());
        constants.push(V::null());
        constants.push(rt.prepared(139, 4658)?);
        constants.push(V::int(1_i64));
        constants.push(rt.prepared(139, 4649)?);
        constants.push(V::str("f"));
        constants.push(rt.prepared(140, 4710)?);
        constants.push(rt.prepared(140, 4721)?);
        constants.push(V::str("z"));
        constants.push(rt.prepared(140, 4729)?);
        constants.push(rt.prepared(142, 4807)?);
        constants.push(rt.prepared(142, 4813)?);
        constants.push(rt.prepared(142, 4818)?);
        constants.push(rt.prepared(142, 4826)?);
        constants.push(rt.prepared(145, 4896)?);
        constants.push(rt.prepared(145, 4910)?);
        constants.push(V::str("!"));
        constants.push(V::list(vec![V::empty_map(), V::empty_map()]));
        constants.push(rt.prepared(149, 5103)?);
        constants.push(rt.prepared(149, 5105)?);
        constants.push(rt.prepared(150, 5134)?);
        constants.push(V::bytes(&[97, 98, 222, 192]));
        constants.push(V::bytes(&[222]));
        constants.push(V::bytes(&[97, 98, 222]));
        constants.push(V::bytes(&[222, 192]));
        constants.push(V::bytes(&[97]));
        constants.push(V::bytes(&[98]));
        constants.push(V::bytes(&[192]));
        constants.push(V::str("changed"));
        constants.push(V::bytes(&[90]));
        constants.push(V::bytes(&[81]));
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
            shape9,
            shape10,
            shape11,
            shape12,
            shape13,
            shape14,
            shape15,
            constants,
            checks,
        })
    }
}

fn xsh_0_case_copies(rt: &mut Runtime<'_>, image: &Image, call_site: CallSite, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(0);
let mut s3 = rt.split(s1, "");
let mut s4 = V::empty_list();
let mut s5 = (0_i64);
while (s5 < s3.borrow().list_count()) { rt.poll_while(call_site, At(0, 947, 1008))?; { let item = V::int(s5); rt.list_push(&mut s4, item); }
s5 = { let value = (1_i64); rt.add(s5, value, At(0, 995, 1006))? };
 }
if (s0 == (1_i64)) { { let key = rt.add(s5, (1_i64), At(0, 1029, 1039))?; let value = V::int(rt.add((9223372036854775807_i64), s5, At(0, 1043, 1071))?); rt.list_store(&mut s4, key, value, At(0, 1023, 1071))?; }
 }
if (s0 == (2_i64)) { { let key = rt.add((9223372036854775807_i64), s5, At(0, 1094, 1122))?; let value = V::int(rt.list_int_at(s4.borrow(), rt.add(s5, (1_i64), At(0, 1132, 1142))?, At(0, 1126, 1143))?); rt.list_store(&mut s4, key, value, At(0, 1088, 1143))?; }
 }
if (s0 == (3_i64)) { s5 = rt.sub(rt.list_int_at(s4.borrow(), rt.add(s5, (1_i64), At(0, 1175, 1185))?, At(0, 1169, 1186))?, rt.list_int_at(s4.borrow(), rt.add(s5, (2_i64), At(0, 1195, 1205))?, At(0, 1189, 1206))?, At(0, 1169, 1206))?;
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
{ let list = s4.clone(); let mut position = 0; while let Some(value) = list.borrow().get_int(position) { rt.poll(At(0, 1383, 1435))?; position += 1; let mut s10 = value; { let key = (1_i64); let value = V::int(s10); rt.list_store(&mut s4, key, value, At(0, 1403, 1419))?; }
s9 = { let value = s10; rt.add(s9, value, At(0, 1420, 1433))? };
 } }
return Ok({ let f0 = s6; let f1 = s4; let f2 = s8; let f3 = s7; let f4 = V::int(s9); image.shape0.record([f1, f0, f3, f2, f4]) });
}

fn xsh_1_checked(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(1);
if (s0 < (2_i64)) { return Err::<i64, Exit>({ let s2 = image.constants[0].clone(); { let s3 = s0; raise("Case", "Case", "Failed", vec![("message", s2), ("code", V::int(s3))]) } });
 }
return Ok::<i64, Exit>(s0);
}

fn xsh_2_case_kept_result(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(2);
let len1 = (s1.len() as i64);
let mut s3 = { let result = { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 1783, 1793))) }.map(V::int); rt.settle(result)? };
let mut s4 = match { let a0 = len1; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 1808, 1832))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 1808, 1833))) };
if (s0 == (7_i64)) { return unwrap(s3).map(|value| value.borrow().int());
 }
return Ok::<i64, Exit>(s4);
}

fn xsh_3_case_result_items(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(3);
let len1 = (s1.len() as i64);
let mut s3 = V::empty_list();
{ let item = { let result = { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 1963, 1973))) }.map(V::int); rt.settle(result)? }; rt.list_push(&mut s3, item); }
{ let item = { let result = { let a0 = len1; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 1987, 2011))) }.map(V::int); rt.settle(result)? }; rt.list_push(&mut s3, item); }
return Ok::<i64, Exit>(rt.add(s3.borrow().list_count(), match unwrap(rt.list_at(s3.borrow(), (0_i64), At(0, 2033, 2041))?.to_owned()).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (40_i64) } }, At(0, 2018, 2048))?);
}

fn xsh_4_case_result_choice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(4);
let mut s3 = (if (s1 == "") { { { let result = { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2144, 2154))) }.map(V::int); rt.settle(result)? } } } else { { { let result = { let a0 = (3_i64); rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2164, 2174))) }.map(V::int); rt.settle(result)? } } });
return Ok::<i64, Exit>(rt.add(match unwrap(s3).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (100_i64) } }, (1_i64), At(0, 2182, 2201))?);
}

fn xsh_5_case_result_record(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(5);
let len1 = (s1.len() as i64);
return Ok({ let f0 = { let result = { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2269, 2279))) }.map(V::int); rt.settle(result)? }; let f1 = V::int(len1); image.shape1.record([f0, f1]) });
}

fn xsh_6_case_unsigned_let(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(6);
let len1 = (s1.len() as i64);
let mut s3 = { let value = rt.sub(s0, (2_i64), At(0, 2379, 2384))?; rt.unsigned(value, "value", "UInt", At(0, 2362, 2385))? };
return Ok(rt.add(s3, len1, At(0, 2387, 2409))?);
}

fn xsh_7_case_unsigned_assign(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(7);
let len1 = (s1.len() as i64);
let mut s3 = { let value = len1; rt.unsigned(value, "value", "UInt", At(0, 2469, 2502))? };
s3 = { let value = s0; rt.unsigned(value, "assignment", "UInt", At(0, 2504, 2513))? };
s3 = { let value = { let value = (1_i64); rt.sub(s3, value, At(0, 2515, 2525))? }; rt.unsigned(value, "assignment", "UInt", At(0, 2515, 2525))? };
return Ok(s3);
}

fn xsh_8_case_parts(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(8);
return Ok(rt.add((rt.split(s1, "")).borrow().list_count(), rt.mul((rt.split(s1, ",")).borrow().list_count(), s0, At(0, 2604, 2629))?, At(0, 2581, 2629))?);
}

fn xsh_9_case_call_order(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(9);
let len1 = (s1.len() as i64);
return Ok::<i64, Exit>({ let left = match { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2781, 2791))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2781, 2792))) }; let right = match { let a0 = rt.sub(len1, (1_i64), At(0, 2803, 2822))?; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2795, 2823))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2795, 2824))) }; rt.add(left, right, At(0, 2781, 2824))? });
}

fn xsh_10_case_written_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(10);
let len1 = (s1.len() as i64);
let mut s3 = V::list(vec![V::int(s0), V::int((2_i64))]);
{ let list = s3.clone(); let mut position = 0; while let Some(value) = list.borrow().get_int(position) { rt.poll(At(0, 2979, 3062))?; position += 1; let mut s4 = value; { let item = V::int(rt.add(s4, len1, At(0, 3016, 3039))?); rt.list_push(&mut s3, item); }
{ let key = (0_i64); let value = V::int((9_i64)); rt.list_store(&mut s3, key, value, At(0, 3045, 3059))?; }
 } }
return Ok(s3);
}

fn xsh_11_case_kept_items(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(11);
let mut s3 = V::list(vec![rt.split(s1, ","), V::list(vec![V::str(s1)])]);
return Ok({ let mut items = Vec::new(); { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 3178, 3193))?; position += 1; let mut s4 = value; { let list = s4; let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 3194, 3209))?; position += 1; let mut s5 = value; if ((s5.text().len() as i64) != s0) { let item = s5.to_owned(); items.push(item); } } } } } V::list(items) });
}

fn xsh_12_case_guard(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(12);
let mut s3 = rt.split(s1, ",");
let mut s4 = match s3.borrow().get(s0) { Some(value) => value.to_owned(), None => { return Ok(image.constants[1].clone());
 unreachable!("a guard body that ends") } };
return Ok(s4);
}

fn xsh_13_case_find(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(13);
return Ok(match find(s1, "b") { None => { s0 }, Some(value) => { let s3 = value; { rt.mul({ let s4 = s3; s4 }, (2_i64), At(0, 3469, 3482))? } } });
}

fn xsh_14_case_edges(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(14);
let mut s3 = (if s1.starts_with("a") { { (1_i64) } } else { { (0_i64) } });
let mut s4 = (if s1.ends_with("b") { { (2_i64) } } else { { (0_i64) } });
return Ok(rt.add(rt.add(s3, s4, At(0, 3740, 3752))?, s0, At(0, 3740, 3756))?);
}

fn xsh_15_propagated(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(15);
return Ok::<i64, Exit>({ let left = match { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 3896, 3906))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3896, 3907))) }; let right = (1_i64); rt.add(left, right, At(0, 3896, 3911))? });
}

fn xsh_16_returned(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(16);
return { let a0 = rt.sub(s0, (1_i64), At(0, 3966, 3971))?; rt.enter_call(15); let result = xsh_15_propagated(rt, image, a0); result.map_err(|exit| rt.left(exit, 15, At(0, 3955, 3972))) };
}

fn xsh_17_held(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(17);
let mut s2 = { let result = { let a0 = s0; rt.enter_call(15); let result = xsh_15_propagated(rt, image, a0); result.map_err(|exit| rt.left(exit, 15, At(0, 4026, 4039))) }.map(V::int); rt.settle(result)? };
return unwrap(s2).map(|value| value.borrow().int());
}

fn xsh_18_stated(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<(), Exit> {
let _profile_frame = rt.profile_frame(18);
if (match { let a0 = s0; rt.enter_call(16); let result = xsh_16_returned(rt, image, a0); result.map_err(|exit| rt.left(exit, 16, At(0, 4105, 4116))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4105, 4117))) } < (0_i64)) { return Err::<(), Exit>(failure("negative"));
 }
return Ok(());
}

fn xsh_19_case_path_returned(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(19);
let len1 = (s1.len() as i64);
return Ok::<i64, Exit>({ let left = match { let a0 = s0; rt.enter_call(16); let result = xsh_16_returned(rt, image, a0); result.map_err(|exit| rt.left(exit, 16, At(0, 4190, 4201))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4190, 4202))) }; let right = match { let a0 = len1; rt.enter_call(16); let result = xsh_16_returned(rt, image, a0); result.map_err(|exit| rt.left(exit, 16, At(0, 4205, 4230))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4205, 4231))) }; rt.add(left, right, At(0, 4190, 4231))? });
}

fn xsh_20_case_path_kept(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(20);
let len1 = (s1.len() as i64);
return Ok::<i64, Exit>({ let left = match { let a0 = s0; rt.enter_call(17); let result = xsh_17_held(rt, image, a0); result.map_err(|exit| rt.left(exit, 17, At(0, 4297, 4304))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4297, 4305))) }; let right = match { let a0 = len1; rt.enter_call(17); let result = xsh_17_held(rt, image, a0); result.map_err(|exit| rt.left(exit, 17, At(0, 4308, 4329))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4308, 4330))) }; rt.add(left, right, At(0, 4297, 4330))? });
}

fn xsh_21_case_path_stated(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(21);
let len1 = (s1.len() as i64);
match { let a0 = s0; rt.enter_call(18); let result = xsh_18_stated(rt, image, a0); result.map_err(|exit| rt.left(exit, 18, At(0, 4403, 4412))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4403, 4413))) };
match { let a0 = len1; rt.enter_call(18); let result = xsh_18_stated(rt, image, a0); result.map_err(|exit| rt.left(exit, 18, At(0, 4415, 4438))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4415, 4439))) };
return Ok::<i64, Exit>(s0);
}

fn xsh_22_case_path_handled(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(22);
let len1 = (s1.len() as i64);
return Ok::<i64, Exit>({ let left = match { let a0 = s0; rt.enter_call(16); let result = xsh_16_returned(rt, image, a0); result.map_err(|exit| rt.left(exit, 16, At(0, 4598, 4609))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; match { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 4613, 4623))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4613, 4624))) } } }; let right = len1; rt.add(left, right, At(0, 4597, 4643))? });
}

fn xsh_23_case_path_unpropagated(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(23);
if (s1 == "") { return { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 4721, 4731))) };
 }
return { let a0 = s0; rt.enter_call(16); let result = xsh_16_returned(rt, image, a0); result.map_err(|exit| rt.left(exit, 16, At(0, 4750, 4761))) };
}

fn xsh_24_case_spin(rt: &mut Runtime<'_>, image: &Image, call_site: CallSite, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(24);
let mut s3 = (0_i64);
while ((s1 == "spin") || ((s3 < s0) && (s3 < (3_i64)))) { rt.poll_while(call_site, At(0, 4825, 4922))?; s3 = (if (s3 < (1000_i64)) { { rt.add(s3, (1_i64), At(0, 4899, 4907))? } } else { { (0_i64) } });
 }
return Ok(s3);
}

fn xsh_25_size_of(rt: &mut Runtime<'_>, image: &Image, s0: &str, s1: i64, s2: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(25);
let len0 = (s0.len() as i64);

if (s0 == "") { return Ok(image.constants[2].clone());
 }
if (len0 < s1) { return Ok(image.constants[3].clone());
 } else { return Ok(s2.to_owned());
 }
unreachable!("a body without a value")
}

fn xsh_26_moved(rt: &mut Runtime<'_>, image: &Image, p0: V, s1: i64, s2: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(26);
let s0 = p0.borrow();
let mut s4 = p0;
{ let value = { let value = s1; let old = image.shape2.field(s4.borrow(), 4, At(0, 5348, 5365))?.int(); V::int(rt.add(old, value, At(0, 5348, 5365))?) }; image.shape2.store(&mut s4, 4, value, At(0, 5348, 5365))?; }
{ let value = { let value = V::str(s2); V::concat(&[image.shape2.field(s4.borrow(), 0, At(0, 5367, 5384))?.text(), value.text()]) }; image.shape2.store(&mut s4, 0, value, At(0, 5367, 5384))?; }
{ let item = V::int(s1); image.shape2.push(&mut s4, 2, item, At(0, 5386, 5404))?; }
{ let value = V::str(s2); image.shape2.store(&mut s4, 1, value, At(0, 5406, 5422))?; }
return Ok(s4);
}

fn xsh_27_size_name(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(27);
return Ok({ let subject = s0.to_owned(); if subject.borrow().is("Empty") { { image.constants[7].clone() } } else if subject.borrow().is("Short") { { image.constants[8].clone() } } else if subject.borrow().is("Long") { { image.constants[9].clone() } } else { unreachable!("a match that names every variant") } });
}

fn xsh_28_case_variants(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(28);
let mut s3 = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[5].borrow(); rt.enter_call(25); let result = xsh_25_size_of(rt, image, a0, a1, a2); result }?;
let mut s6 = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[10].borrow(); rt.enter_call(25); let result = xsh_25_size_of(rt, image, a0, a1, a2); result }?;
let mut s7 = (if same(s3.borrow(), s6.borrow()) { { image.constants[11].clone() } } else { { image.constants[12].clone() } });
let mut s8 = (if (s0 > (1_i64)) { { image.constants[13].clone() } } else { { image.constants[14].clone() } });
if (!same(s3.borrow(), s8.borrow()) && !s3.borrow().is("Short")) { return Ok(V::concat(&[({ let a0 = s3.borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result }?).borrow().text(), "!", s7.text()]));
 }
return Ok(V::concat(&[({ let a0 = s3.borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result }?).borrow().text(), s7.text(), ({ let a0 = { let a0 = s1; let a1 = s0; let a2 = image.constants[5].borrow(); rt.enter_call(25); let result = xsh_25_size_of(rt, image, a0, a1, a2); result }?; rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0.borrow()); result }?).borrow().text()]));
}

fn xsh_29_case_record_stores(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(29);
let mut s3 = { let f0 = image.constants[15].clone(); let f1 = V::int((1_i64)); let f2 = V::str(s1); let f3 = V::empty_list(); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
{ let value = { let a0 = s1; let a1 = (3_i64); let a2 = image.constants[5].borrow(); rt.enter_call(25); let result = xsh_25_size_of(rt, image, a0, a1, a2); result }?; image.shape2.store(&mut s4, 3, value, At(0, 6120, 6148))?; }
{ let value = { let value = s0; let old = image.shape2.field(s4.borrow(), 4, At(0, 6150, 6168))?.int(); V::int(rt.add(old, value, At(0, 6150, 6168))?) }; image.shape2.store(&mut s4, 4, value, At(0, 6150, 6168))?; }
{ let value = { let value = (1_i64); let old = image.shape2.field(s4.borrow(), 4, At(0, 6170, 6188))?.int(); V::int(rt.sub(old, value, At(0, 6170, 6188))?) }; image.shape2.store(&mut s4, 4, value, At(0, 6170, 6188))?; }
let mut s5 = { let a0 = s4.clone(); let a1 = s0; let a2 = "moved"; rt.enter_call(26); let result = xsh_26_moved(rt, image, a0, a1, a2); result }?;
{ let value = image.shape2.field(s5.borrow(), 2, At(0, 6235, 6245))?.to_owned(); image.shape2.store(&mut s4, 2, value, At(0, 6221, 6246))?; }
{ let item = V::int(s0); image.shape2.push(&mut s4, 2, item, At(0, 6248, 6267))?; }
return Ok(V::list(vec![s3, s4, s5.clone(), { let a0 = s5.clone(); let a1 = (1_i64); let a2 = "again"; rt.enter_call(26); let result = xsh_26_moved(rt, image, a0, a1, a2); result }?]));
}

fn xsh_30_wound(rt: &mut Runtime<'_>, image: &Image, p0: V, s1: i64) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(30);
let s0 = p0.borrow();
let k0 = image.shape2.field(s0, 4, At(0, 6427, 6438))?.int();
let k1 = image.shape2.field(s0, 0, At(0, 6440, 6450))?.to_owned();
let k2 = image.shape2.field(s0, 2, At(0, 6481, 6491))?.to_owned();
let mut s3 = p0;
{ let value = V::int(s1); image.shape2.store(&mut s3, 4, value, At(0, 6394, 6410))?; }
{ let value = { let mut text = String::new(); let part = V::int(k0); rt.show(&mut text, &part, At(0, 6427, 6438))?; text.push_str(k1.text()); let part = V::int(image.shape2.field(s3.borrow(), 4, At(0, 6452, 6462))?.int()); rt.show(&mut text, &part, At(0, 6452, 6462))?; V::string(text) }; image.shape2.store(&mut s3, 0, value, At(0, 6412, 6465))?; }
{ let item = V::int(k2.borrow().list_int_count()); image.shape2.push(&mut s3, 2, item, At(0, 6467, 6499))?; }
if ((k2.borrow().list_int_count() == 0) || k1.text().is_empty()) { { let value = V::null(); image.shape2.store(&mut s3, 1, value, At(0, 6553, 6569))?; }
 }
return Ok(s3);
}

fn xsh_31_case_record_handed(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(31);
let mut s3 = { let f0 = image.constants[16].clone(); let f1 = V::int(s0); let f2 = V::str(s1); let f3 = V::list(vec![V::int(s0)]); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
s3 = { let a0 = s3; let a1 = (2_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?;
s3 = { let a0 = s3.clone(); let a1 = image.shape2.field(s3.borrow(), 4, At(0, 6838, 6849))?.int(); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?;
let mut s5 = s3.clone();
for mut s6 in [(1_i64), (2_i64)] { rt.poll(At(0, 6874, 6936))?; s3 = { let a0 = { let a0 = s3; let a1 = s6; let a2 = "moved"; rt.enter_call(26); let result = xsh_26_moved(rt, image, a0, a1, a2); result }?; let a1 = s6; rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?;
 }
return Ok(V::list(vec![s4.clone(), s5, s3, { let a0 = s4.clone(); let a1 = (9_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?]));
}

fn xsh_32_case_bytes(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(32);
let mut s5 = V::list(vec![match byte_at(s1, s0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 7066, 7068))?), Some(value) => { let s3 = value; V::int(s3) } }, match byte_at(s1, rt.sub((0_i64), (1_i64), At(0, 7083, 7085))?) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 7090, 7092))?), Some(value) => { let s4 = value; V::int(s4) } }]);
if (match byte_at(s1, s0) { Some(value) => value, None => (-1_i64) } == (98_i64)) { { let item = V::int((1_i64)); rt.list_push(&mut s5, item); }
 }
if (match byte_at(s1, rt.add(s0, (1_i64), At(0, 7156, 7161))?) { Some(value) => value, None => (-1_i64) } != (44_i64)) { { let item = V::int((2_i64)); rt.list_push(&mut s5, item); }
 }
if ((match byte_at(s1, (0_i64)) { Some(value) => value, None => (-1_i64) } >= (97_i64)) && (match byte_at(s1, (0_i64)) { Some(value) => value, None => (-1_i64) } <= (98_i64))) { { let item = V::int((3_i64)); rt.list_push(&mut s5, item); }
 }
let mut s7 = rt.byte_slice(s1, (0_i64), (1_i64), At(0, 7259, 7280))?;
{ let value = V::list(vec![match ord(s7.text()) { None => V::int((0_i64)), Some(value) => { let s8 = value; V::int(s8) } }, match ord(s1) { None => V::int((0_i64)), Some(value) => { let s9 = value; V::int(s9) } }]); rt.list_extend(&mut s5, &value); }
return Ok(s5);
}

fn xsh_33_case_byte_overflow(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(33);
return Ok(match byte_at(s1, rt.add(s0, (9223372036854775807_i64), At(0, 7405, 7428))?) { None => s0, Some(value) => { let s3 = value; s3 } });
}

fn xsh_34_case_division(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(34);
let len1 = (s1.len() as i64);
let mut s3 = rt.sub(rt.sub((0_i64), (9223372036854775807_i64), At(0, 7497, 7517))?, (1_i64), At(0, 7497, 7521))?;
if (s1 == "") { return Ok(rt.div(s3, rt.sub(s0, (1_i64), At(0, 7538, 7543))?, At(0, 7531, 7544))?);
 }
if (s1 == "ab") { return Ok(rt.rem(s3, s0, At(0, 7570, 7577))?);
 }
return Ok(rt.sub(rt.div(rt.add(rt.mul(s0, (7_i64), At(0, 7599, 7604))?, (3_i64), At(0, 7599, 7608))?, (2_i64), At(0, 7598, 7613))?, rt.rem(s0, rt.sub(len1, (8_i64), At(0, 7621, 7640))?, At(0, 7616, 7641))?, At(0, 7598, 7641))?);
}

fn xsh_35_case_regex(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<bool, Exit> {
let _profile_frame = rt.profile_frame(35);
let mut s3 = { let text = V::str(s1); rt.matches(image.constants[17].borrow(), text.text(), At(0, 7702, 7729))? };
return Ok((s3 || ((s0 > (1_i64)) && { let text = V::concat(&[s1, (rt.byte_slice("é", (0_i64), (0_i64), At(0, 7773, 7794))?).borrow().text()]); rt.matches(image.constants[18].borrow(), text.text(), At(0, 7750, 7795))? })));
}

fn xsh_36_case_numbers(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(36);
let mut s3 = match parse_int(({ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 7869, 7870))?; V::string(text) }).borrow().text()) { Some(value) => value, None => { return Ok(rt.sub((0_i64), (5_i64), At(0, 7899, 7901))?);
 unreachable!("a guard body that ends") } };
let mut s4 = match parse_int(s1) { Some(value) => value, None => { return Ok(s3);
 unreachable!("a guard body that ends") } };
return Ok(rt.add(s3, s4, At(0, 7965, 7978))?);
}

fn xsh_37_lookup(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(37);
if (s0 == (0_i64)) { return Ok(V::null());
 }
if ((s0 == (1_i64)) && (s1 == "")) { return Ok(V::null());
 }
return Ok(match image.constants[19].borrow().text_entry(s1) { Some(value) => value.to_owned(), None => V::str(s1) });
}

fn xsh_38_case_optional_binding(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(38);
let mut s3 = image.constants[1].clone();
match present({ let a0 = s0; let a1 = s1; rt.enter_call(37); let result = xsh_37_lookup(rt, image, a0, a1); result }?) { Some(value) => { let mut s4 = value; s3 = V::concat(&[s4.text(), "."]);
 }, None => { if (s0 == (0_i64)) { s3 = { let value = image.constants[20].clone(); V::concat(&[s3.text(), value.text()]) };
 } else { s3 = { let value = V::str(s1); V::concat(&[s3.text(), value.text()]) };
 }
 } }
return Ok(s3);
}

fn xsh_39_case_from_end(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(39);
let mut s3 = rt.split(s1, ",");
let mut s4 = rt.from_end(s3.borrow(), 1, At(0, 8434, 8443))?.to_owned();
if (s0 < (2_i64)) { return Ok(s4);
 }
return Ok(V::concat(&[s4.text(), rt.from_end(s3.borrow(), 3, At(0, 8478, 8487))?.text()]));
}

fn xsh_40_case_decode(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(40);
let mut s3 = match { let text = V::concat(&["\"", s1, (if (s0 == (2_i64)) { "" } else { "\"" })]); rt.decode(text.text(), At(0, 8556, 8615)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Ok(image.constants[21].clone());
 unreachable!("a guard body that ends") } } };
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.checks[0], At(0, 8665, 8683)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Ok(image.constants[22].clone());
 unreachable!("a guard body that ends") } } };
return Ok(s4);
}

fn xsh_41_case_decode_error(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(41);
let mut s3 = match { let text = (if (s0 > (2_i64)) { { V::str(s1) } } else { { { let mut text = String::new(); text.push_str("["); let part = V::int(s0); rt.show(&mut text, &part, At(0, 8840, 8841))?; text.push_str("]"); V::string(text) } } }); rt.decode(text.text(), At(0, 8799, 8847)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 8799, 8848))) };
return Ok::<V, Exit>(match { let value = s3; rt.require(value, &image.checks[1], At(0, 8854, 8869)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 8854, 8870))) });
}

fn xsh_42_case_ranges(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(42);
let mut s4 = { let mut items = Vec::new(); { let start = (1_i64); let end = rt.add(s0, (1_i64), At(0, 8966, 8971))?; let range = rt.range(start, end, At(0, 8957, 8972))?; for value in range { rt.poll(At(0, 8945, 8972))?; let mut s3 = value; let item = V::int(s3); items.push(item); } } V::list(items) };
{ let start = s0; let end = rt.sub(s0, (3_i64), At(0, 8997, 9002))?; let range = rt.range(start, end, At(0, 8988, 9003))?; for value in range { rt.poll(At(0, 8976, 9027))?; let mut s5 = value; { let item = V::int(rt.mul(s5, (10_i64), At(0, 9015, 9024))?); rt.list_push(&mut s4, item); }
 } }
{ let start = s0; let end = s0; let range = rt.range(start, end, At(0, 9043, 9054))?; for value in range { rt.poll(At(0, 9030, 9074))?; let mut s6 = value; { let item = V::int(s6); rt.list_push(&mut s4, item); }
 } }
{ let start = (0_i64); let end = count_chars(s1); let range = rt.range(start, end, At(0, 9089, 9117))?; for value in range { rt.poll(At(0, 9077, 9200))?; let mut s7 = value; if (s7 == (1_i64)) { continue;
 }
if (s7 > (3_i64)) { break;
 }
{ let item = V::int(rt.add(s7, (100_i64), At(0, 9185, 9195))?); rt.list_push(&mut s4, item); }
 } }
return Ok(s4);
}

fn xsh_43_case_range_ends(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(43);
let len1 = (s1.len() as i64);
let mut s3 = (0_i64);
{ let start = rt.sub((9223372036854775807_i64), s0, At(0, 9296, 9319))?; let end = (9223372036854775807_i64); let range = rt.range(start, end, At(0, 9290, 9341))?; for value in range { rt.poll(At(0, 9278, 9381))?; let mut s4 = value; s3 = { let value = rt.sub(s4, (9223372036854775800_i64), At(0, 9353, 9379))?; rt.add(s3, value, At(0, 9344, 9379))? };
 } }
{ let start = rt.add(s3, len1, At(0, 9402, 9425))?; let end = rt.sub(s3, (90_i64), At(0, 9427, 9437))?; let range = rt.range(start, end, At(0, 9396, 9438))?; for value in range { rt.poll(At(0, 9384, 9478))?; let mut s5 = value; if (s5 < s3) { break;
 }
s3 = { let value = (1_i64); rt.add(s3, value, At(0, 9466, 9476))? };
 } }
{ let start = rt.sub((0_i64), (9223372036854775807_i64), At(0, 9499, 9519))?; let end = (if (s0 > (3_i64)) { { (9223372036854775807_i64) } } else { { rt.sub((0_i64), (9223372036854775807_i64), At(0, 9561, 9584))? } }); let range = rt.range(start, end, At(0, 9493, 9587))?; for value in range { rt.poll(At(0, 9481, 9605))?; let mut s6 = value; s3 = { let value = s6; rt.add(s3, value, At(0, 9590, 9603))? };
 } }
return Ok(s3);
}

fn xsh_44_case_map_index(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(44);
let mut s3 = V::empty_map();
let mut s4 = V::empty_map();
{ let list = rt.split(s1, ","); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 9739, 9824))?; position += 1; let mut s5 = value; { let key = (s5.text().len() as i64); let value = V::int(s0); rt.int_map_store(&mut s3, key, value); }
{ let key = s0; let value = V::list(vec![s5.to_owned(), V::str(s1)]); rt.int_map_store(&mut s4, key, value); }
 } }
let mut s6 = rt.int_at(s4.borrow(), s0, At(0, 9837, 9846))?.to_owned();
return Ok(rt.add(rt.add(rt.add(rt.int_at(s3.borrow(), (1_i64), At(0, 9849, 9858))?.int(), s6.borrow().list_count(), At(0, 9849, 9870))?, count_chars(rt.list_at(rt.int_at(s4.borrow(), s0, At(0, 9873, 9882))?, (1_i64), At(0, 9873, 9885))?.text()), At(0, 9849, 9899))?, (if (s0 > (3_i64)) { { rt.int_at(s3.borrow(), s0, At(0, 9914, 9923))?.int() } } else { { (0_i64) } }), At(0, 9849, 9937))?);
}

fn xsh_45_case_join(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(45);
let mut s3 = rt.split(s1, ",");
let mut s5 = { let mut items = Vec::new(); { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 10033, 10050))?; position += 1; let mut s4 = value; if ((s4.text().len() as i64) > (40_i64)) { let item = s4.to_owned(); items.push(item); } } } V::list(items) };
return Ok(V::concat(&[(rt.join(s3.borrow(), image.constants[23].borrow(), At(0, 10078, 10093))?).borrow().text(), (rt.join(s3.borrow(), image.constants[24].borrow(), At(0, 10096, 10110))?).borrow().text(), (rt.join(s5.borrow(), (V::str(s1)).borrow(), At(0, 10113, 10128))?).borrow().text(), (rt.join((V::list(vec![{ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 10135, 10136))?; V::string(text) }, V::str(s1)])).borrow(), (V::str(s1)).borrow(), At(0, 10131, 10156))?).borrow().text()]));
}

fn xsh_46_case_constant_records(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(46);
let mut s3 = { let f0 = image.constants[24].clone(); let f1 = V::empty_list(); let f2 = V::null(); image.shape3.record([f1, f2, f0]) };
let mut s4 = image.constants[25].clone();
{ let value = V::int(s0); image.shape3.store(&mut s4, 1, value, At(0, 10277, 10290))?; }
{ let item = V::int(s0); image.shape3.push(&mut s4, 0, item, At(0, 10292, 10306))?; }
let mut s5 = V::list(vec![image.constants[26].clone(), s4.clone(), s3.clone()]);
if text_in("a", s1) { { let item = image.constants[27].clone(); rt.list_push(&mut s5, item); }
 }
return Ok(s5);
}

fn xsh_49_case_record_field_order(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(49);
let len1 = (s1.len() as i64);
return Ok({ let f0 = V::int(rt.add(s0, (1_i64), At(0, 11258, 11263))?); let f1 = V::int(rt.add(rt.add(s0, len1, At(0, 11271, 11290))?, (2_i64), At(0, 11271, 11294))?); image.shape4.record([f1, f0]) });
}

fn xsh_50_record_list_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(50);
if (s0 < (0_i64)) { return Err::<V, Exit>(failure("negative item"));
 }
return Ok::<V, Exit>({ let f0 = V::str(s1); let f1 = V::bool((s0 == (0_i64))); let f2 = V::int(rt.add(s0, (1_i64), At(0, 11507, 11512))?); let f3 = V::int(rt.add(s0, (2_i64), At(0, 11520, 11525))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_51_case_record_direct_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(51);
return Ok::<V, Exit>({ let mut items = Vec::new(); { let list = V::list(vec![V::int(s0), V::int((0_i64))]); let mut position = 0; while let Some(value) = list.borrow().get_int(position) { rt.poll(At(0, 11644, 11659))?; position += 1; let mut s3 = value; let item = match { let a0 = s3; let a1 = s1; rt.enter_call(50); let result = xsh_50_record_list_item(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 50, At(0, 11617, 11642))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11617, 11643))) }; items.push(item); } } V::list(items) });
}

fn xsh_52_record_mixed_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(52);
if (s0 < (0_i64)) { return Err::<V, Exit>(failure("negative item"));
 }
return Ok::<V, Exit>({ let f0 = V::str(s1); let f1 = V::bool((s0 == (0_i64))); let f2 = V::int(rt.add(s0, (1_i64), At(0, 11806, 11811))?); let f3 = V::int(rt.add(s0, (2_i64), At(0, 11819, 11824))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_53_case_record_mixed_consumer(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(53);
let mut s3 = match { let a0 = s0; let a1 = s1; rt.enter_call(52); let result = xsh_52_record_mixed_item(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 52, At(0, 11989, 12015))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 11989, 12016))) };
let mut s5 = { let mut items = Vec::new(); { let list = V::list(vec![V::int((0_i64)), V::int(s0)]); let mut position = 0; while let Some(value) = list.borrow().get_int(position) { rt.poll(At(0, 12059, 12074))?; position += 1; let mut s4 = value; let item = match { let a0 = s4; let a1 = s1; rt.enter_call(52); let result = xsh_52_record_mixed_item(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 52, At(0, 12031, 12057))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12031, 12058))) }; items.push(item); } } V::list(items) };
return Ok::<V, Exit>({ let f0 = V::int(image.shape5.field(s3.borrow(), 1, At(0, 12089, 12099))?.int()); let f1 = s5; image.shape6.record([f0, f1]) });
}

fn xsh_54_record_narrow(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(54);
return Ok(s0.to_owned());
}

fn xsh_55_case_record_width(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(55);
let mut s3 = { let f0 = V::int(s0); let f1 = V::str(s1); image.shape7.record([f1, f0]) };
return Ok({ let a0 = s3.borrow(); rt.enter_call(54); let result = xsh_54_record_narrow(rt, image, a0); result }?);
}

fn xsh_56_long_list_item(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64, s2: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(56);
if (s0 == rt.sub(s1, (1_i64), At(0, 12621, 12627))?) { return Err::<V, Exit>({ let s4 = image.constants[28].clone(); { let s5 = s1; raise("Case", "Case", "Failed", vec![("message", s4), ("code", V::int(s5))]) } });
 }
return Ok::<V, Exit>({ let f0 = V::str(s2); let f1 = V::bool((s1 == (0_i64))); let f2 = V::int(s1); let f3 = V::int(rt.add(s1, (1_i64), At(0, 12678, 12684))?); image.shape5.record([f1, f3, f2, f0]) });
}

fn xsh_57_case_long_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(57);
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(5); let item = match { let a0 = s0; let a1 = (0_i64); let a2 = s1; rt.enter_call(56); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 56, At(0, 12767, 12793))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12767, 12794))) }; items.push(item); let item = match { let a0 = s0; let a1 = (1_i64); let a2 = s1; rt.enter_call(56); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 56, At(0, 12796, 12822))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12796, 12823))) }; items.push(item); let item = match { let a0 = s0; let a1 = (2_i64); let a2 = s1; rt.enter_call(56); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 56, At(0, 12825, 12851))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12825, 12852))) }; items.push(item); let item = match { let a0 = s0; let a1 = (3_i64); let a2 = s1; rt.enter_call(56); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 56, At(0, 12860, 12886))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12860, 12887))) }; items.push(item); let item = match { let a0 = s0; let a1 = (4_i64); let a2 = s1; rt.enter_call(56); let result = xsh_56_long_list_item(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 56, At(0, 12889, 12915))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 12889, 12916))) }; items.push(item); V::list(items) });
}

fn xsh_58_case_long_nested(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(58);
let len1 = (s1.len() as i64);
return Ok({ let mut items = Vec::with_capacity(5); let item = { let mut items = Vec::with_capacity(5); let item = V::int(s0); items.push(item); let item = V::int((0_i64)); items.push(item); let item = V::int((1_i64)); items.push(item); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((1_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); let item = V::int((4_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((2_i64)); items.push(item); let item = V::int((3_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((4_i64)); items.push(item); let item = V::int((5_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::with_capacity(5); let item = V::int((3_i64)); items.push(item); let item = V::int((4_i64)); items.push(item); let item = V::int((5_i64)); items.push(item); let item = V::int(s0); items.push(item); let item = V::int((6_i64)); items.push(item); V::list(items) }; items.push(item); let item = { let mut items = Vec::new(); { let start = (0_i64); let end = rt.rem(len1, (6_i64), At(0, 13214, 13233))?; let range = rt.range(start, end, At(0, 13205, 13234))?; for value in range { rt.poll(At(0, 13196, 13234))?; let mut s3 = value; let item = V::int(s3); items.push(item); } } V::list(items) }; items.push(item); V::list(items) });
}

fn xsh_59_case_long_record_snapshots(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(59);
let mut s3 = { let f0 = image.constants[29].clone(); let f1 = V::int(s0); let f2 = V::str(s1); let f3 = V::list(vec![V::int(s0)]); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = s3.clone();
s3 = { let a0 = s3; let a1 = (2_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?;
let mut s5 = s3.clone();
s3 = { let a0 = s3; let a1 = (3_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?;
return Ok({ let mut items = Vec::with_capacity(6); let item = s4.clone(); items.push(item); let item = s5.clone(); items.push(item); let item = s3.clone(); items.push(item); let item = { let a0 = s4.clone(); let a1 = (9_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?; items.push(item); let item = { let a0 = s5.clone(); let a1 = (10_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?; items.push(item); let item = { let a0 = s3.clone(); let a1 = (11_i64); rt.enter_call(30); let result = xsh_30_wound(rt, image, a0, a1); result }?; items.push(item); V::list(items) });
}

fn xsh_60_case_list_shapes(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(60);
let len1 = (s1.len() as i64);
let mut s3 = V::empty_list();
let mut s4 = V::list(vec![V::int(s0), V::int(len1), V::int((0_i64)), V::int((1_i64))]);
let mut s5 = image.constants[30].clone();
return Ok(V::list(vec![s3, s4, s5]));
}

fn xsh_61_long_word(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(61);
return Ok({ let mut text = String::new(); let part = V::int(s0); rt.show(&mut text, &part, At(0, 13842, 13843))?; text.push_str(s1); V::string(text) });
}

fn xsh_62_case_long_checks_defaults(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(62);
let mut s3 = match { let text = (if (s0 > (2_i64)) { { V::str(s1) } } else { { image.constants[33].clone() } }); rt.decode(text.text(), At(0, 14081, 14131)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 14081, 14132))) };
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.checks[2], At(0, 14149, 14167)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 14149, 14168))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(6); let item = { let a0 = (2_i64); let a1 = "default"; rt.enter_call(61); let result = xsh_61_long_word(rt, image, a0, a1); result }?; items.push(item); let item = { let a0 = s0; let a1 = "default"; rt.enter_call(61); let result = xsh_61_long_word(rt, image, a0, a1); result }?; items.push(item); let item = { let a0 = s0; let a1 = s1; rt.enter_call(61); let result = xsh_61_long_word(rt, image, a0, a1); result }?; items.push(item); let item = match image.constants[34].borrow().text_entry("a") { Some(value) => value.to_owned(), None => image.constants[24].clone() }; items.push(item); let item = s4; items.push(item); let item = V::str(s1); items.push(item); V::list(items) });
}

fn xsh_63_case_word_ops(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(63);
let len1 = (s1.len() as i64);
let mut s3 = rt.sub(rt.mul(s0, (9_i64), At(0, 14330, 14335))?, (4_i64), At(0, 14330, 14339))?;
let mut s4 = rt.add(len1, (7_i64), At(0, 14353, 14372))?;
let mut s5 = rt.word_sar((((s3 & s4) | rt.add(s0, (1_i64), At(0, 14415, 14420))?) ^ rt.word_shr(s3, (1_i64), At(0, 14431, 14447))?), (2_i64), At(0, 14387, 14460))?;
return Ok(rt.add(rt.word_shr(rt.word_shl(s5, (3_i64), At(0, 14463, 14480))?, (1_i64), At(0, 14463, 14492))?, (rt.word_sar(rt.sub(s0, (3_i64), At(0, 14496, 14501))?, (4_i64), At(0, 14495, 14514))? & rt.sub((0_i64), (1_i64), At(0, 14524, 14526))?), At(0, 14463, 14527))?);
}

fn xsh_64_case_word_shift_count(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(64);
let mut s3 = (if (s1 == "") { { s0 } } else { { (2_i64) } });
return Ok((rt.word_shl(rt.mul(s0, (3_i64), At(0, 14634, 14639))?, s3, At(0, 14633, 14656))? ^ rt.word_shr(rt.add(s0, (1_i64), At(0, 14667, 14672))?, s3, At(0, 14666, 14689))?));
}

fn xsh_65_case_bytes_reads(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(65);
let len1 = (s1.len() as i64);
let mut s3 = len1;
let mut s7 = V::list(vec![V::int(image.constants[35].borrow().bytes_count()), match rt.byte_at(image.constants[35].borrow(), s0) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 14841, 14843))?), Some(value) => { let s4 = value; V::int(s4) } }, match rt.byte_at(image.constants[35].borrow(), rt.sub((0_i64), (1_i64), At(0, 14866, 14868))?) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 14873, 14875))?), Some(value) => { let s5 = value; V::int(s5) } }, match rt.byte_at(image.constants[35].borrow(), (40_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 14905, 14907))?), Some(value) => { let s6 = value; V::int(s6) } }]);
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), s0) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 14958, 14960))?), Some(value) => { let s8 = value; V::int(s8) } }, match rt.bytes_read_be(image.constants[35].borrow(), (4_i64), s0) { None => V::int(rt.sub((0_i64), (5_i64), At(0, 14999, 15001))?), Some(value) => { let s9 = value; V::int(s9) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (8_i64), (1_i64)) { None => V::int(rt.sub((0_i64), (6_i64), At(0, 15052, 15054))?), Some(value) => { let s10 = value; V::int(s10) } }, match rt.bytes_read_be(image.constants[35].borrow(), (8_i64), (1_i64)) { None => V::int(rt.sub((0_i64), (7_i64), At(0, 15093, 15095))?), Some(value) => { let s11 = value; V::int(s11) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (2_i64), (2_i64)) { None => V::int(rt.sub((0_i64), (8_i64), At(0, 15146, 15148))?), Some(value) => { let s12 = value; V::int(s12) } }, match rt.bytes_read_le(image.constants[35].borrow(), (3_i64), (2_i64)) { None => V::int(rt.sub((0_i64), (9_i64), At(0, 15187, 15189))?), Some(value) => { let s13 = value; V::int(s13) } }, match rt.bytes_read_le(image.constants[35].borrow(), (1_i64), (40_i64)) { None => V::int(rt.sub((0_i64), (10_i64), At(0, 15229, 15232))?), Some(value) => { let s14 = value; V::int(s14) } }]); rt.list_extend(&mut s7, &value); }
{ let value = V::list(vec![match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), rt.add(s0, s3, At(0, 15277, 15285))?) { None => V::int(rt.sub((0_i64), (11_i64), At(0, 15290, 15293))?), Some(value) => { let s15 = value; V::int(s15) } }, match rt.bytes_read_be(image.constants[35].borrow(), (2_i64), s3) { None => V::int(rt.sub((0_i64), (12_i64), At(0, 15335, 15338))?), Some(value) => { let s16 = value; V::int(s16) } }]); rt.list_extend(&mut s7, &value); }
if (match rt.bytes_read_le(image.constants[35].borrow(), (4_i64), (0_i64)) { None => (0_i64), Some(value) => { let s17 = value; s17 } } > (0_i64)) { { let item = V::int((1_i64)); rt.list_push(&mut s7, item); }
 }
if (rt.byte_at(image.constants[35].borrow(), (1_i64)) == Some((98_i64))) { { let item = V::int((2_i64)); rt.list_push(&mut s7, item); }
 }
if (image.constants[35].borrow().bytes_count() == 0) { { let item = V::int((3_i64)); rt.list_push(&mut s7, item); }
 }
return Ok(s7);
}

fn xsh_66_case_bytes_sum(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(66);
let len1 = (s1.len() as i64);
let mut s3 = (if (s0 < (0_i64)) { { (0_i64) } } else if (s0 > image.constants[35].borrow().bytes_count()) { { image.constants[35].borrow().bytes_count() } } else { { s0 } });
let mut s4 = len1;
let mut s5 = (0_i64);
{ let bytes = image.constants[35].borrow(); for byte in bytes.bytes() { rt.poll(At(0, 15706, 15804))?; let mut s6 = *byte as i64; if (s5 < s3) { s4 = { let value = rt.mul(s6, rt.add(s5, (1_i64), At(0, 15773, 15782))?, At(0, 15765, 15783))?; rt.add(s4, value, At(0, 15756, 15783))? };
 }
s5 = { let value = (1_i64); rt.add(s5, value, At(0, 15790, 15801))? };
 } }
return Ok(rt.add(s4, s5, At(0, 15807, 15820))?);
}

fn xsh_67_case_bytes_slice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(67);
let len1 = (s1.len() as i64);
let mut s3 = rt.byte_slice_to_end(s1, (if (s1 == "") { { (0_i64) } } else { { (1_i64) } }), At(0, 15893, 15940))?;
let mut s4 = rt.byte_slice_to_end(s1, len1, At(0, 15954, 15986))?;
let mut s5 = (if (s0 < (0_i64)) { { (0_i64) } } else { { s0 } });
let mut s6 = rt.bytes_slice(image.constants[35].borrow(), s5, Some((4_i64)), At(0, 16047, 16081))?;
let mut s7 = rt.bytes_slice(image.constants[35].borrow(), s5, Option::<i64>::None, At(0, 16099, 16130))?;
let mut s8 = (if (s0 < (0_i64)) { { (1_i64) } } else { { s0 } });
let mut s9 = rt.bytes_slice(image.constants[35].borrow(), s8, Some((2_i64)), At(0, 16185, 16213))?;
let mut s10 = rt.bytes_slice(s6.borrow(), (1_i64), Some((2_i64)), At(0, 16228, 16245))?;
return Ok({ let mut items = Vec::with_capacity(8); let item = V::int((s3.text().len() as i64)); items.push(item); let item = V::int((s4.text().len() as i64)); items.push(item); let item = V::int(s6.borrow().bytes_count()); items.push(item); let item = V::int(s7.borrow().bytes_count()); items.push(item); let item = V::int(s9.borrow().bytes_count()); items.push(item); let item = V::int(s10.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s6.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 16358, 16360))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s10.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 16382, 16384))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); V::list(items) });
}

fn xsh_68_case_bytes_pack(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(68);
let mut s3 = (if (s1 == "") { { image.constants[36].clone() } } else { { image.constants[37].clone() } });
let mut s4 = match rt.bytes_pack_le(s0, (8_i64), At(0, 16521, 16540)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16521, 16541))) };
let mut s5 = match rt.bytes_pack_be(s0, (4_i64), At(0, 16554, 16573)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16554, 16574))) };
let mut s6 = match { let endian = s3.clone(); rt.bytes_pack_signed(s0, (8_i64), endian.text(), At(0, 16590, 16620)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16590, 16621))) };
let mut s7 = match { let endian = image.constants[37].clone(); rt.bytes_pack_signed(s0, (4_i64), endian.text(), At(0, 16641, 16671)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 16641, 16672))) };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(10); let item = V::int(s4.borrow().bytes_count()); items.push(item); let item = V::int(s5.borrow().bytes_count()); items.push(item); let item = V::int(s6.borrow().bytes_count()); items.push(item); let item = V::int(s7.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 16753, 16755))?), Some(value) => { let s8 = value; V::int(s8) } }; items.push(item); let item = match rt.byte_at(s5.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 16775, 16777))?), Some(value) => { let s9 = value; V::int(s9) } }; items.push(item); let item = match rt.byte_at(s4.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 16804, 16806))?), Some(value) => { let s10 = value; V::int(s10) } }; items.push(item); let item = match rt.byte_at(s6.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 16829, 16831))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s7.borrow(), (3_i64)) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 16858, 16860))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); let item = match rt.bytes_read_le(s4.borrow(), (8_i64), (0_i64)) { None => V::int(rt.sub((0_i64), (5_i64), At(0, 16891, 16893))?), Some(value) => { let s13 = value; V::int(s13) } }; items.push(item); V::list(items) });
}

fn xsh_69_case_bytes_pack_errors(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(69);
let mut s3 = match rt.bytes_pack_le(s0, (3_i64), At(0, 16977, 16996)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[38].clone() } };
let mut s4 = match rt.bytes_pack_be(s0, (4_i64), At(0, 17023, 17042)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[39].clone() } };
let mut s5 = (if (s1 == "") { { image.constants[40].clone() } } else { { V::str(s1) } });
let mut s6 = match { let endian = s5.clone(); rt.bytes_pack_signed(s0, (4_i64), endian.text(), At(0, 17128, 17158)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[41].clone() } };
return Ok({ let mut items = Vec::with_capacity(6); let item = V::int(s3.borrow().bytes_count()); items.push(item); let item = V::int(s4.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 17222, 17224))?), Some(value) => { let s7 = value; V::int(s7) } }; items.push(item); let item = match rt.byte_at(s4.borrow(), (7_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 17247, 17249))?), Some(value) => { let s8 = value; V::int(s8) } }; items.push(item); let item = V::int(s6.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s6.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 17286, 17288))?), Some(value) => { let s9 = value; V::int(s9) } }; items.push(item); V::list(items) });
}

fn xsh_70_error_make(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(70);
return Ok(error_value("Case", "Case", "Failed", vec![("message", V::str(s1)), ("code", V::int(s0))]));
}

fn xsh_71_case_error_raised(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(71);
return Err::<i64, Exit>({ let error = { let a0 = rt.add(s0, (1_i64), At(0, 17451, 17456))?; let a1 = s1; rt.enter_call(70); let result = xsh_70_error_make(rt, image, a0, a1); result }?; raise_value(error) });
}

fn xsh_72_case_error_branch(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(72);
if (s0 < (0_i64)) { return Err::<i64, Exit>({ let s3 = V::str(s1); { let s4 = s0; raise("Case", "Case", "Failed", vec![("message", s3), ("code", V::int(s4))]) } });
 } else { return Ok::<i64, Exit>(rt.mul(s0, (2_i64), At(0, 17593, 17598))?);
 }
unreachable!("a body without a value")
}

fn xsh_73_case_error_fallback(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(73);
let mut s3 = match { let a0 = s0; let a1 = s1; rt.enter_call(71); let result = xsh_71_case_error_raised(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 71, At(0, 17672, 17698))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; rt.sub((0_i64), (7_i64), At(0, 17702, 17704))? } };
let mut s4 = match { let a0 = s0; let a1 = s1; rt.enter_call(72); let result = xsh_72_case_error_branch(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 72, At(0, 17720, 17746))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; rt.sub((0_i64), (9_i64), At(0, 17750, 17752))? } };
return Ok(rt.add(s3, s4, At(0, 17755, 17769))?);
}

fn xsh_74_case_discard_comp(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(74);
let len1 = (s1.len() as i64);
let mut s3 = { let mut items = Vec::new(); { let start = (0_i64); let end = (6_i64); let range = rt.range(start, end, At(0, 17862, 17870))?; for _ in range { rt.poll(At(0, 17853, 17870))?; let item = V::int(s0); items.push(item); } } V::list(items) };
let mut s4 = { let mut items = Vec::new(); { let bytes = image.constants[35].borrow(); for _ in bytes.bytes() { rt.poll(At(0, 17907, 17928))?; let item = V::int(len1); items.push(item); } } V::list(items) };
let mut s6 = { let mut items = Vec::new(); { let start = (0_i64); let end = (10_i64); let range = rt.range(start, end, At(0, 17967, 17976))?; for value in range { rt.poll(At(0, 17954, 17976))?; let mut s5 = value; if (rt.rem(s5, (2_i64), At(0, 17980, 17989))? == (1_i64)) { let item = V::int(s5); items.push(item); } } } V::list(items) };
let mut s8 = { let mut items = Vec::new(); { let list = image.constants[42].borrow(); let mut position = 0; while let Some(value) = list.get_int(position) { rt.poll(At(0, 18017, 18039))?; position += 1; let mut s7 = value; let item = V::int(s7); items.push(item); } } V::list(items) };
return Ok(V::list(vec![s3, s4, s6, s8]));
}

fn xsh_75_case_bytes_module(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(75);
let mut s3 = V::bytes(s1.as_bytes());
let mut s4 = rt.bytes_concat((V::list(vec![s3.clone(), image.constants[43].clone(), V::bytes("xy".as_bytes())])).borrow(), At(0, 18202, 18256))?;
let mut s5 = match rt.bytes_zero(rt.add(s0, (2_i64), At(0, 18282, 18287))?, At(0, 18271, 18288)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 18271, 18289))) };
let mut s6 = match rt.bytes_from_ints((V::list(vec![V::int((65_i64)), V::int((66_i64)), V::int(s0), V::int((255_i64))])).borrow(), At(0, 18303, 18336)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 18303, 18337))) };
let mut s8 = match rt.bytes_with(s4.borrow(), (1_i64), image.constants[44].borrow(), At(0, 18354, 18388)) { None => image.constants[38].clone(), Some(value) => { let s7 = value; s7.clone() } };
let mut s10 = match rt.bytes_with(s4.borrow(), (100_i64), image.constants[44].borrow(), At(0, 18415, 18451)) { None => image.constants[45].clone(), Some(value) => { let s9 = value; s9.clone() } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(10); let item = V::int(s3.borrow().bytes_count()); items.push(item); let item = V::int(s4.borrow().bytes_count()); items.push(item); let item = V::int(s5.borrow().bytes_count()); items.push(item); let item = V::int(s6.borrow().bytes_count()); items.push(item); let item = V::int(s8.borrow().bytes_count()); items.push(item); let item = V::int(s10.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s8.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 18582, 18584))?), Some(value) => { let s11 = value; V::int(s11) } }; items.push(item); let item = match rt.byte_at(s8.borrow(), (1_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 18608, 18610))?), Some(value) => { let s12 = value; V::int(s12) } }; items.push(item); let item = match rt.byte_at(s8.borrow(), (2_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 18634, 18636))?), Some(value) => { let s13 = value; V::int(s13) } }; items.push(item); let item = match rt.byte_at(s6.borrow(), (2_i64)) { None => V::int(rt.sub((0_i64), (4_i64), At(0, 18657, 18659))?), Some(value) => { let s14 = value; V::int(s14) } }; items.push(item); V::list(items) });
}

fn xsh_76_case_bytes_module_errors(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(76);
let len1 = (s1.len() as i64);
let mut s3 = match rt.bytes_zero(rt.sub(s0, len1, At(0, 18762, 18781))?, At(0, 18751, 18782)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[46].clone() } };
let mut s4 = match rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((256_i64))])).borrow(), At(0, 18807, 18832)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[47].clone() } };
let mut s5 = match rt.bytes_from_ints((V::list(vec![V::int(s0), V::int(rt.sub((0_i64), (1_i64), At(0, 18882, 18884))?)])).borrow(), At(0, 18862, 18886)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[48].clone() } };
let mut s6 = rt.bytes_concat(image.constants[49].borrow(), At(0, 18916, 18932))?;
return Ok(V::list(vec![V::int(s3.borrow().bytes_count()), V::int(s4.borrow().bytes_count()), V::int(s5.borrow().bytes_count()), V::int(s6.borrow().bytes_count())]));
}

fn xsh_77_frame_size_sum(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(77);
return Ok({ let subject = s0.to_owned(); if subject.borrow().is("Idle") { { (0_i64) } } else if subject.borrow().is("Payload") && subject.borrow().tag_arity() == 1 { let field2 = subject.borrow().tag_field(0, At(0, 0, 0))?; let mut s2 = field2.int(); { s2 } } else if subject.borrow().is("Note") && subject.borrow().tag_arity() == 2 { let field3 = subject.borrow().tag_field(0, At(0, 0, 0))?; let mut s3 = field3.int(); let field4 = subject.borrow().tag_field(1, At(0, 0, 0))?; let mut s4 = field4.to_owned(); { rt.add(s3, (s4.text().len() as i64), At(0, 19298, 19319))? } } else { unreachable!("a match that names every variant") } });
}

fn xsh_78_frame_rank(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(78);
return Ok({ let subject = s0.to_owned(); if subject.borrow().is("Idle") { { (0_i64) } } else if subject.borrow().is("Payload") && subject.borrow().tag_arity() == 1 && same(subject.borrow().tag_field(0, At(0, 0, 0))?, (V::int((1_i64))).borrow()) { { (11_i64) } } else if subject.borrow().is("Payload") && subject.borrow().tag_arity() == 1 { let field2 = subject.borrow().tag_field(0, At(0, 0, 0))?; let mut s2 = field2.int(); { s2 } } else if subject.borrow().is("Note") && subject.borrow().tag_arity() == 2 && same(subject.borrow().tag_field(0, At(0, 0, 0))?, (V::int((2_i64))).borrow()) && same(subject.borrow().tag_field(1, At(0, 0, 0))?, image.constants[50].borrow()) { { (20_i64) } } else if subject.borrow().is("Note") && subject.borrow().tag_arity() == 2 { let field3 = subject.borrow().tag_field(0, At(0, 0, 0))?; let mut s3 = field3.int(); { s3 } } else { unreachable!("a match that names every variant") } });
}

fn xsh_79_case_variant_patterns(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(79);
let mut s3 = image.constants[51].clone();
let mut s4 = { let f0 = V::int(rt.add(s0, (1_i64), At(0, 19607, 19612))?); rt.tag("Frame", "Payload", vec![f0]) };
let mut s5 = { let f0 = V::int(s0); let f1 = V::str(s1); rt.tag("Frame", "Note", vec![f0, f1]) };
let mut s6 = { let f0 = V::int((1_i64)); rt.tag("Frame", "Payload", vec![f0]) };
let mut s7 = { let f0 = V::int((2_i64)); let f1 = image.constants[50].clone(); rt.tag("Frame", "Note", vec![f0, f1]) };
return Ok({ let mut items = Vec::with_capacity(8); let item = V::int({ let a0 = s3.borrow(); rt.enter_call(77); let result = xsh_77_frame_size_sum(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s4.borrow(); rt.enter_call(77); let result = xsh_77_frame_size_sum(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s5.borrow(); rt.enter_call(77); let result = xsh_77_frame_size_sum(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s3.borrow(); rt.enter_call(78); let result = xsh_78_frame_rank(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s4.borrow(); rt.enter_call(78); let result = xsh_78_frame_rank(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s6.borrow(); rt.enter_call(78); let result = xsh_78_frame_rank(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s5.borrow(); rt.enter_call(78); let result = xsh_78_frame_rank(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s7.borrow(); rt.enter_call(78); let result = xsh_78_frame_rank(rt, image, a0); result }?); items.push(item); V::list(items) });
}

fn xsh_80_case_variant_fields(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(80);
let mut s3 = { let f0 = V::int(rt.add(s0, (1_i64), At(0, 19939, 19944))?); rt.tag("Frame", "Payload", vec![f0]) };
let mut s4 = { let f0 = V::int(rt.add(s0, (1_i64), At(0, 19967, 19972))?); rt.tag("Frame", "Payload", vec![f0]) };
let mut s5 = { let f0 = V::int(s0); rt.tag("Frame", "Payload", vec![f0]) };
let mut s6 = { let f0 = V::int(s0); let f1 = V::str(s1); rt.tag("Frame", "Note", vec![f0, f1]) };
let mut s7 = image.constants[52].clone();
return Ok({ let mut items = Vec::with_capacity(6); let item = V::bool(same(s3.borrow(), s4.borrow())); items.push(item); let item = V::bool(same(s3.borrow(), s5.borrow())); items.push(item); let item = V::bool(same(s3.borrow(), s7.borrow())); items.push(item); let item = V::bool(same(s7.borrow(), image.constants[53].borrow())); items.push(item); let item = V::bool(same(s6.borrow(), ({ let f0 = V::int(s0); let f1 = V::str(s1); rt.tag("Frame", "Note", vec![f0, f1]) }).borrow())); items.push(item); let item = V::bool(same(s6.borrow(), ({ let f0 = V::int(s0); let f1 = V::concat(&[s1, "!"]); rt.tag("Frame", "Note", vec![f0, f1]) }).borrow())); items.push(item); V::list(items) });
}

fn xsh_81_variant_helper(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(81);
return Ok(rt.add(rt.mul(s0, (2_i64), At(0, 20212, 20217))?, (1_i64), At(0, 20212, 20221))?);
}

fn xsh_82_case_variant_call(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(82);
let mut s3 = { let f0 = V::int({ let a0 = s0; rt.enter_call(81); let result = xsh_81_variant_helper(rt, image, a0); result }?); let f1 = V::str(s1); rt.tag("Frame", "Note", vec![f0, f1]) };
let mut s4 = { let f0 = V::int({ let a0 = rt.add(s0, (1_i64), At(0, 20451, 20456))?; rt.enter_call(81); let result = xsh_81_variant_helper(rt, image, a0); result }?); rt.tag("Frame", "Payload", vec![f0]) };
let mut s5 = image.constants[54].clone();
return Ok(V::list(vec![(if same(s3.borrow(), ({ let f0 = V::int(rt.add(rt.mul(s0, (2_i64), At(0, 20504, 20509))?, (1_i64), At(0, 20504, 20513))?); let f1 = V::str(s1); rt.tag("Frame", "Note", vec![f0, f1]) }).borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }), (if same(s4.borrow(), ({ let f0 = V::int(rt.add(rt.mul(s0, (2_i64), At(0, 20561, 20566))?, (3_i64), At(0, 20561, 20570))?); rt.tag("Frame", "Payload", vec![f0]) }).borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }), (if same(s5.borrow(), image.constants[55].borrow()) { { V::int((1_i64)) } } else { { V::int((0_i64)) } })]));
}

fn xsh_83_case_record_spread(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(83);
let mut s3 = { let f0 = image.constants[56].clone(); let f1 = V::int((1_i64)); let f2 = V::str(s1); let f3 = V::empty_list(); let f4 = V::null(); image.shape2.record([f2, f4, f3, f0, f1]) };
let mut s4 = { let base = s3.clone(); let f0 = V::int(s0); let f1 = V::list(vec![V::int(s0)]); image.shape2.record([image.shape2.field(base.borrow(), 0, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 1, At(0, 0, 0))?.to_owned(), f1, image.shape2.field(base.borrow(), 3, At(0, 0, 0))?.to_owned(), f0]) };
let mut s5 = { let base = s4.clone(); let f0 = V::concat(&[s1, "!"]); image.shape2.record([f0, image.shape2.field(base.borrow(), 1, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 2, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 3, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 4, At(0, 0, 0))?.to_owned()]) };
let mut s6 = { let base = s3.clone(); let f0 = V::int((7_i64)); let f1 = V::int(rt.add(s0, (2_i64), At(0, 20864, 20869))?); image.shape2.record([image.shape2.field(base.borrow(), 0, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 1, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 2, At(0, 0, 0))?.to_owned(), image.shape2.field(base.borrow(), 3, At(0, 0, 0))?.to_owned(), f1]) };
return Ok(V::list(vec![s3, s4, s5, s6]));
}

fn xsh_84_case_const_spread(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(84);
let mut s3 = { let base = image.constants[57].clone(); let f0 = V::str(s1); image.shape3.record([image.shape3.field(base.borrow(), 0, At(0, 0, 0))?.to_owned(), image.shape3.field(base.borrow(), 1, At(0, 0, 0))?.to_owned(), f0]) };
let mut s4 = { let base = s3.clone(); let f0 = V::int(s0); image.shape3.record([image.shape3.field(base.borrow(), 0, At(0, 0, 0))?.to_owned(), f0, image.shape3.field(base.borrow(), 2, At(0, 0, 0))?.to_owned()]) };
return Ok(V::list(vec![s3, s4]));
}

fn xsh_85_pick_index(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(85);
if (s0 > (2_i64)) { return Ok((2_i64));
 } else { return Ok(s0);
 }
unreachable!("a body without a value")
}

fn xsh_86_pick_key(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(86);
if (s0 > (0_i64)) { return Ok(V::str(s1));
 } else { return Ok(image.constants[58].clone());
 }
unreachable!("a body without a value")
}

fn xsh_87_pick_bytes(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(87);
if (s0 > (1_i64)) { return Ok(image.constants[59].clone());
 } else { return Ok(image.constants[60].clone());
 }
unreachable!("a body without a value")
}

fn xsh_88_case_method_call_args(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(88);
let mut s3 = image.constants[61].clone();
let mut s4 = image.constants[62].clone();
let mut s5 = V::empty_list();
{ let item = match { let a0 = s3.borrow(); let a1 = { let a0 = s0; rt.enter_call(85); let result = xsh_85_pick_index(rt, image, a0); result }?; rt.list_get(a0, a1) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 21511, 21536))) }; rt.list_push(&mut s5, item); }
{ let item = match { let a1_value = { let a0 = s0; let a1 = s1; rt.enter_call(86); let result = xsh_86_pick_key(rt, image, a0, a1); result }?; let a1 = a1_value.text(); image.constants[63].borrow().text_entry(a1) } { Some(value) => value.to_owned(), None => V::int(rt.sub((0_i64), (1_i64), At(0, 21587, 21589))?) }; rt.list_push(&mut s5, item); }
{ let item = { let subject = { let result = { let a0 = image.constants[64].borrow(); let a1_value = { let a0 = s0; let a1 = s1; rt.enter_call(86); let result = xsh_86_pick_key(rt, image, a0, a1); result }?; let a1 = a1_value.text(); rt.text_map_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s6 = value; { V::int((s6.text().len() as i64)) } }, None => { { V::int(rt.sub((0_i64), (2_i64), At(0, 21677, 21679))?) } } } }; rt.list_push(&mut s5, item); }
{ let item = match { let a0 = s4.borrow(); let a1_value = { let a0 = s0; rt.enter_call(87); let result = xsh_87_pick_bytes(rt, image, a0); result }?; let a1 = a1_value.borrow(); let a2 = { let a0 = s0; rt.enter_call(85); let result = xsh_85_pick_index(rt, image, a0); result }?; rt.bytes_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (3_i64), At(0, 21743, 21745))?), Some(value) => { let s10 = value; V::int(s10) } }; rt.list_push(&mut s5, item); }
{ let item = (if { let a0 = s4.borrow(); let a1_value = { let a0 = s0; rt.enter_call(87); let result = xsh_87_pick_bytes(rt, image, a0); result }?; let a1 = a1_value.borrow(); rt.bytes_starts_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s5, item); }
{ let item = (if { let a0 = s4.borrow(); let a1_value = { let a0 = s0; rt.enter_call(87); let result = xsh_87_pick_bytes(rt, image, a0); result }?; let a1 = a1_value.borrow(); rt.bytes_ends_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s5, item); }
{ let item = V::int((({ let a0 = s4.borrow(); rt.bytes_hex(a0) }).borrow().text().len() as i64)); rt.list_push(&mut s5, item); }
{ let item = V::int((({ let a0 = s1; let a1_value = { let a0 = s0; let a1 = s1; rt.enter_call(86); let result = xsh_86_pick_key(rt, image, a0, a1); result }?; let a1 = a1_value.text(); let a2 = "XY"; rt.text_replace(a0, a1, a2) }).borrow().text().len() as i64)); rt.list_push(&mut s5, item); }
{ let item = match { let a0 = s1; let a1_value = { let a0 = s0; let a1 = s1; rt.enter_call(86); let result = xsh_86_pick_key(rt, image, a0, a1); result }?; let a1 = a1_value.text(); let a2 = { let a0 = s0; rt.enter_call(85); let result = xsh_85_pick_index(rt, image, a0); result }?; rt.text_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (4_i64), At(0, 22034, 22036))?), Some(value) => { let s17 = value; V::int(s17) } }; rt.list_push(&mut s5, item); }
return Ok::<V, Exit>(s5);
}

fn xsh_89_case_list_slice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(89);
let mut s3 = (if (s0 < (0_i64)) { { image.constants[65].clone() } } else { { image.constants[66].clone() } });
let mut s4 = rt.slice_value(s3.borrow(), Some((1_i64)), Option::<i64>::None, At(0, 22283, 22293))?;
let mut s5 = rt.slice_value(s3.borrow(), Option::<i64>::None, Some((2_i64)), At(0, 22309, 22319))?;
let mut s6 = rt.slice_value(s3.borrow(), Some((1_i64)), Some((3_i64)), At(0, 22332, 22343))?;
let mut s7 = rt.slice_value(s3.borrow(), Some(rt.sub((0_i64), (2_i64), At(0, 22362, 22364))?), Option::<i64>::None, At(0, 22356, 22367))?;
let mut s8 = rt.slice_value((V::str(s1)).borrow(), Some((1_i64)), Option::<i64>::None, At(0, 22381, 22390))?;
let mut s9 = rt.slice_value(image.constants[66].borrow(), Some(s0), Some(rt.add(s0, (2_i64), At(0, 22421, 22426))?), At(0, 22405, 22427))?;
return Ok({ let mut items = Vec::with_capacity(10); let item = V::int(s4.borrow().list_int_count()); items.push(item); let item = V::int(s5.borrow().list_int_count()); items.push(item); let item = V::int(s6.borrow().list_int_count()); items.push(item); let item = V::int(s7.borrow().list_int_count()); items.push(item); let item = V::int((s8.text().len() as i64)); items.push(item); let item = V::int(s9.borrow().list_int_count()); items.push(item); let item = V::int(rt.list_int_at(s4.borrow(), (0_i64), At(0, 22513, 22524))?); items.push(item); let item = V::int(rt.list_int_at(s6.borrow(), (0_i64), At(0, 22526, 22532))?); items.push(item); let item = V::int(rt.list_int_at(s7.borrow(), (0_i64), At(0, 22534, 22540))?); items.push(item); let item = V::int(rt.list_int_at(s9.borrow(), (0_i64), At(0, 22542, 22550))?); items.push(item); V::list(items) });
}

fn xsh_90_case_bytes_loop_slice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(90);
let len1 = (s1.len() as i64);
let mut s3 = image.constants[62].clone();
let mut s4 = (0_i64);
{ let bytes_value = rt.slice_value(s3.borrow(), Some(s0), Option::<i64>::None, At(0, 22759, 22768))?; let bytes = bytes_value.borrow(); for byte in bytes.bytes() { rt.poll(At(0, 22747, 22804))?; let mut s5 = *byte as i64; s4 = rt.add(rt.mul(s4, (31_i64), At(0, 22783, 22793))?, s5, At(0, 22783, 22800))?;
 } }
let mut s6 = (0_i64);
{ let bytes_value = rt.slice_value(s3.borrow(), Some((1_i64)), Some((3_i64)), At(0, 22832, 22842))?; let bytes = bytes_value.borrow(); for byte in bytes.bytes() { rt.poll(At(0, 22823, 22863))?; let mut s7 = *byte as i64; s6 = { let value = (1_i64); rt.add(s6, value, At(0, 22849, 22860))? };
 } }
let mut s8 = (if (s0 > (2_i64)) { { rt.slice_value(s3.borrow(), Some((2_i64)), Some((4_i64)), At(0, 22890, 22900))? } } else { { s3.clone() } });
let mut s9 = (0_i64);
{ let bytes = s8.borrow(); for byte in bytes.bytes() { rt.poll(At(0, 22942, 23009))?; let mut s10 = *byte as i64; s9 = { let value = rt.add(s10, len1, At(0, 22983, 23005))?; rt.add(s9, value, At(0, 22967, 23006))? };
 } }
let mut s11 = (0_i64);
{ let bytes_value = match rt.bytes_with(s3.borrow(), (1_i64), image.constants[67].borrow(), At(0, 23042, 23074)) { None => image.constants[68].clone(), Some(value) => { let s12 = value; s12.clone() } }; let bytes = bytes_value.borrow(); for byte in bytes.bytes() { rt.poll(At(0, 23030, 23120))?; let mut s13 = *byte as i64; s11 = rt.add(rt.mul(s11, (3_i64), At(0, 23098, 23109))?, s13, At(0, 23098, 23116))?;
 } }
return Ok(V::list(vec![V::int(s4), V::int(s6), V::int(s9), V::int(s11)]));
}

fn xsh_91_case_str_map(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(91);
let mut s3 = V::empty_map();
{ let key = s1; let value = V::bool(true); rt.text_map_store(&mut s3, key, value); }
{ let key = "fixed"; let value = V::bool((s0 > (1_i64))); rt.text_map_store(&mut s3, key, value); }
let mut s4 = (if rt.member((V::str(s1)).borrow(), s3.borrow(), At(0, 23364, 23378))? { { (1_i64) } } else { { (0_i64) } });
let mut s5 = (if rt.member(image.constants[69].borrow(), s3.borrow(), At(0, 23414, 23433))? { { (1_i64) } } else { { (0_i64) } });
let mut s6 = (if rt.member(image.constants[70].borrow(), s3.borrow(), At(0, 23468, 23485))? { { (1_i64) } } else { { (0_i64) } });
let mut s7 = V::empty_map();
{ let key = s1; let value = V::int(s0); rt.text_map_store(&mut s7, key, value); }
{ let key = "other"; let value = V::int(rt.add(s0, (1_i64), At(0, 23570, 23575))?); rt.text_map_store(&mut s7, key, value); }
let mut s8 = match s3.borrow().text_entry(s1) { Some(value) => value.bool(), None => false };
let mut s9 = match s7.borrow().text_entry(s1) { Some(value) => value.int(), None => rt.sub((0_i64), (1_i64), At(0, 23648, 23650))? };
let mut s10 = match s7.borrow().text_entry("other") { Some(value) => value.int(), None => rt.sub((0_i64), (1_i64), At(0, 23688, 23690))? };
let mut s11 = V::empty_map();
return Ok({ let mut items = Vec::with_capacity(10); let item = V::int(s4); items.push(item); let item = V::int(s5); items.push(item); let item = V::int(s6); items.push(item); let item = (if s8 { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = V::int(s9); items.push(item); let item = V::int(s10); items.push(item); let item = V::int(s3.borrow().count()); items.push(item); let item = V::int(s7.borrow().count()); items.push(item); let item = (if (s3.borrow().count() == 0) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if (s11.borrow().count() == 0) { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); V::list(items) });
}

fn xsh_92_case_compound_stores(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(92);
let len1 = (s1.len() as i64);
let mut s3 = image.constants[71].clone();
{ let key = rt.rem(s0, (4_i64), At(0, 24085, 24090))?; let rhs = (5_i64); let old = rt.list_at(s3.borrow(), key, At(0, 24078, 24097))?.int(); let value = rt.add(old, rhs, At(0, 24078, 24097))?; rt.list_store(&mut s3, key, V::int(value), At(0, 24078, 24097))?; }
{ let key = (0_i64); let rhs = (1_i64); let old = rt.list_at(s3.borrow(), key, At(0, 24099, 24114))?.int(); let value = rt.sub(old, rhs, At(0, 24099, 24114))?; rt.list_store(&mut s3, key, V::int(value), At(0, 24099, 24114))?; }
{ let key = rt.rem(len1, (4_i64), At(0, 24123, 24142))?; let rhs = rt.mul(s0, (2_i64), At(0, 24147, 24152))?; let old = rt.list_at(s3.borrow(), key, At(0, 24116, 24153))?.int(); let value = rt.add(old, rhs, At(0, 24116, 24153))?; rt.list_store(&mut s3, key, V::int(value), At(0, 24116, 24153))?; }
let mut s4 = image.constants[72].clone();
{ let key = rt.rem(s0, (2_i64), At(0, 24204, 24209))?; let item = V::int(rt.add(s0, (7_i64), At(0, 24215, 24220))?); let mut inner = rt.list_at(s4.borrow(), key, At(0, 24197, 24222))?.to_owned(); rt.list_push(&mut inner, item); rt.list_store(&mut s4, key, inner, At(0, 24197, 24222))?; }
{ let key = (0_i64); let rhs = image.constants[73].clone(); let mut inner = rt.list_at(s4.borrow(), key, At(0, 24224, 24244))?.to_owned(); rt.list_extend(&mut inner, &rhs); rt.list_store(&mut s4, key, inner, At(0, 24224, 24244))?; }
{ let key = (1_i64); let item = V::int(len1); let mut inner = rt.list_at(s4.borrow(), key, At(0, 24246, 24277))?.to_owned(); rt.list_push(&mut inner, item); rt.list_store(&mut s4, key, inner, At(0, 24246, 24277))?; }
return Ok({ let mut items = Vec::with_capacity(9); let item = V::int(rt.list_int_at(s3.borrow(), (0_i64), At(0, 24280, 24289))?); items.push(item); let item = V::int(rt.list_int_at(s3.borrow(), (1_i64), At(0, 24291, 24300))?); items.push(item); let item = V::int(rt.list_int_at(s3.borrow(), (2_i64), At(0, 24302, 24311))?); items.push(item); let item = V::int(rt.list_int_at(s3.borrow(), (3_i64), At(0, 24313, 24322))?); items.push(item); let item = V::int(rt.list_at(s4.borrow(), (0_i64), At(0, 24324, 24333))?.list_int_count()); items.push(item); let item = V::int(rt.list_at(s4.borrow(), (1_i64), At(0, 24341, 24350))?.list_int_count()); items.push(item); let item = V::int(rt.list_int_at(rt.list_at(s4.borrow(), rt.rem(s0, (2_i64), At(0, 24365, 24370))?, At(0, 24358, 24371))?, (0_i64), At(0, 24358, 24374))?); items.push(item); let item = V::int(rt.add(rt.list_int_at(rt.list_at(s4.borrow(), (0_i64), At(0, 24376, 24385))?, (0_i64), At(0, 24376, 24388))?, rt.list_int_at(rt.list_at(s4.borrow(), (0_i64), At(0, 24391, 24400))?, (1_i64), At(0, 24391, 24403))?, At(0, 24376, 24403))?); items.push(item); let item = V::int(rt.list_int_at(rt.list_at(s4.borrow(), (1_i64), At(0, 24405, 24414))?, rt.sub(rt.list_at(s4.borrow(), (1_i64), At(0, 24415, 24424))?.list_int_count(), (1_i64), At(0, 24415, 24434))?, At(0, 24405, 24435))?); items.push(item); V::list(items) });
}

fn xsh_93_case_str_methods(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(93);
let mut s3 = { let a0 = s1; rt.text_upper(a0) };
let mut s4 = { let a0_value = V::concat(&["  ", s1, "  "]); let a0 = a0_value.text(); rt.text_trim(a0) };
let mut s5 = { let a0_value = V::concat(&[s1, "  "]); let a0 = a0_value.text(); rt.text_trim_end(a0) };
let mut s6 = { let a0 = s1; let a1 = "a"; let a2 = "XY"; rt.text_translate(a0, a1, a2) };
let mut s7 = { let a0_value = V::concat(&[" ", s1, " a b "]); let a0 = a0_value.text(); rt.text_fields(a0, "") };
let mut s8 = { let a0_value = V::concat(&[s1, ",a,b"]); let a0 = a0_value.text(); let a1 = ","; rt.text_fields(a0, a1) };
let mut s9 = { let a0 = image.constants[74].borrow(); rt.map_keys(a0) };
let mut s10 = image.constants[75].clone();
let mut s11 = { let a0 = s10.borrow(); let a1 = image.constants[76].borrow(); rt.bytes_compare(a0, a1) };
let mut s12 = { let a0 = s10.borrow(); let a1 = image.constants[75].borrow(); rt.bytes_compare(a0, a1) };
let mut s13 = match present(rt.parse_int_decimal_result(s1, At(0, 25017, 25041))) { Some(value) => value.borrow().int(), None => rt.sub((0_i64), (1_i64), At(0, 25045, 25047))? };
let mut s14 = match present(rt.parse_int_decimal_result("42", At(0, 25063, 25087))) { Some(value) => value.borrow().int(), None => rt.sub((0_i64), (1_i64), At(0, 25091, 25093))? };
let mut s16 = { let subject = { let a0 = "ab"; let a1 = s0; rt.text_repeat(a0, a1) }; match subject.borrow().result_ok(false) { Some(value) => { let mut s15 = value; { (s15.text().len() as i64) } }, None => { { rt.sub((0_i64), (1_i64), At(0, 25164, 25166))? } } } };
let mut s17 = match { let a0 = " "; let a1 = s0; present(rt.text_repeat(a0, a1)) } { Some(value) => value, None => image.constants[24].clone() };
let mut s18 = match { let a0 = image.constants[77].borrow(); let a1 = s0; present(rt.bytes_repeat(a0, a1)) } { Some(value) => value, None => image.constants[68].clone() };
let mut s19 = (match { let a0 = image.constants[77].borrow(); let a1 = s0; rt.bytes_repeat_exit(a0, a1) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 25254, 25271))) }).borrow().bytes_count();
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(20); let item = V::int((s3.text().len() as i64)); items.push(item); let item = V::int((s4.text().len() as i64)); items.push(item); let item = V::int((s5.text().len() as i64)); items.push(item); let item = V::int((s6.text().len() as i64)); items.push(item); let item = V::int(s7.borrow().list_count()); items.push(item); let item = V::int(s8.borrow().list_count()); items.push(item); let item = V::int(s9.borrow().list_count()); items.push(item); let item = V::int((rt.list_at(s9.borrow(), (0_i64), At(0, 25409, 25416))?.text().len() as i64)); items.push(item); let item = (if image.shape8.field(s11.borrow(), 1, At(0, 25432, 25446))?.bool() { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = V::int(image.shape8.field(s11.borrow(), 0, At(0, 25465, 25478))?.int()); items.push(item); let item = V::int(image.shape8.field(s11.borrow(), 3, At(0, 25480, 25493))?.int()); items.push(item); let item = V::int(image.shape8.field(s11.borrow(), 2, At(0, 25495, 25508))?.int()); items.push(item); let item = V::int(image.shape8.field(s11.borrow(), 4, At(0, 25510, 25524))?.int()); items.push(item); let item = (if image.shape8.field(s12.borrow(), 1, At(0, 25529, 25539))?.bool() { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = V::int(s13); items.push(item); let item = V::int(s14); items.push(item); let item = V::int(s16); items.push(item); let item = V::int((s17.text().len() as i64)); items.push(item); let item = V::int(s18.borrow().bytes_count()); items.push(item); let item = V::int(s19); items.push(item); V::list(items) });
}

fn xsh_94_pick_rel(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: i64) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(94);
{ let list = s0; let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 25713, 25768))?; position += 1; let mut s3 = value; if (image.shape9.field(s3, 0, At(0, 25750, 25761))?.int() >= s1) { return Ok(s3.to_owned());
 }
 } }
return Ok(V::null());
}

fn xsh_95_case_utf8_nullmatch(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(95);
let mut s3 = V::bytes(s1.as_bytes());
let mut s5 = { let subject = { let a0 = s3.borrow(); rt.bytes_utf8(a0) }; match subject.borrow().result_ok(false) { Some(value) => { let mut s4 = value; { (s4.text().len() as i64) } }, None => { { rt.sub((0_i64), (1_i64), At(0, 26060, 26062))? } } } };
let mut s6 = count_chars((match { let a0 = s3.borrow(); rt.bytes_utf8_result(a0) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 26082, 26092))) }).borrow().text());
let mut s7 = match rt.bytes_from_ints((V::list(vec![V::int((255_i64)), V::int((254_i64)), V::int(rt.rem(s0, (128_i64), At(0, 26147, 26154))?)])).borrow(), At(0, 26120, 26156)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 26120, 26157))) };
let mut s9 = { let subject = { let a0 = s7.borrow(); rt.bytes_utf8(a0) }; match subject.borrow().result_ok(false) { Some(value) => { let mut s8 = value; { (s8.text().len() as i64) } }, None => { { rt.sub((0_i64), (2_i64), At(0, 26225, 26227))? } } } };
let mut s10 = match { let a0 = s7.borrow(); rt.bytes_utf8_result(a0) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[1].clone() } };
let mut s11 = (({ let a0 = s7.borrow(); rt.bytes_decode_lossy(a0) }).borrow().text().len() as i64);
let mut s12 = image.constants[78].clone();
let mut s13 = { let a0 = s12.borrow(); let a1 = s0; rt.enter_call(94); let result = xsh_94_pick_rel(rt, image, a0, a1); result }?;
let mut s15 = (if s13.borrow().is_null() { { rt.sub((0_i64), (3_i64), At(0, 26449, 26451))? } } else { { { let base = { let s14 = s13.clone(); s14.clone() }; let element = image.shape9.field(base.borrow(), 1, At(0, 26461, 26502))?.int(); element } } });
let mut s16 = { let a0 = image.constants[79].borrow(); let a1 = (1_i64); rt.enter_call(94); let result = xsh_94_pick_rel(rt, image, a0, a1); result }?;
let mut s18 = (if s16.borrow().is_null() { { rt.sub((0_i64), (4_i64), At(0, 26588, 26590))? } } else { { { let base = { let s17 = s16.clone(); s17.clone() }; let element = image.shape9.field(base.borrow(), 1, At(0, 26600, 26639))?.int(); element } } });
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(7); let item = V::int(s5); items.push(item); let item = V::int(s6); items.push(item); let item = V::int(s9); items.push(item); let item = V::int((s10.text().len() as i64)); items.push(item); let item = V::int(s11); items.push(item); let item = V::int(s15); items.push(item); let item = V::int(s18); items.push(item); V::list(items) });
}

fn xsh_96_case_pipelines(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(96);
let len1 = (s1.len() as i64);
let mut s3 = V::list(vec![{ let f0 = image.constants[80].clone(); let f1 = V::int((2_i64)); image.shape10.record([f1, f0]) }, { let f0 = image.constants[81].clone(); let f1 = V::int((1_i64)); image.shape10.record([f1, f0]) }, { let f0 = image.constants[82].clone(); let f1 = V::int(s0); image.shape10.record([f1, f0]) }]);
let mut s5 = { let mut pipeline = s3.clone(); pipeline = { let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 26975, 26994))?; let value = input.borrow().get(position).expect("index in list"); let mut s4 = value.to_owned(); let key = V::int(image.shape10.field(s4.borrow(), 0, At(0, 26991, 26994))?.int()); pairs.push((key, value.to_owned())); position += 1; } rt.sort_pairs(&mut pairs, false, At(0, 26975, 26994))? }; pipeline };
let mut s7 = { let mut pipeline = s5.clone(); pipeline = { let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27009, 27033))?; let value = input.borrow().get(position).expect("index in list"); let mut s6 = value.to_owned(); let key = image.shape10.field(s6.borrow(), 1, At(0, 27028, 27033))?.to_owned(); pairs.push((key, value.to_owned())); position += 1; } rt.sort_pairs(&mut pairs, false, At(0, 27009, 27033))? }; pipeline };
let mut s8 = { let mut pipeline = image.constants[83].clone(); pipeline = { let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27048, 27067))?; let value = input.borrow().get(position).expect("index in list").to_owned(); pairs.push((value.to_owned(), value)); position += 1; } rt.sort_pairs(&mut pairs, false, At(0, 27048, 27067))? }; pipeline };
let mut s10 = { let mut pipeline = s3.clone(); pipeline = { let input = pipeline; let mut out = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27081, 27103))?; let value = input.borrow().get(position).expect("index in list"); let mut s9 = value.to_owned(); if (image.shape10.field(s9.borrow(), 0, At(0, 27095, 27098))?.int() >= (2_i64)) { out.push(value.to_owned()); } position += 1; } V::list(out) }; pipeline };
let mut s12 = { let mut pipeline = image.constants[84].clone(); pipeline = { let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27120, 27167))?; let value = input.borrow().get(position).expect("index in list"); let mut s11 = value.int(); let key = V::int(image.shape10.field(rt.list_at(s3.borrow(), s11, At(0, 27151, 27162))?, 0, At(0, 27151, 27165))?.int()); pairs.push((key, value.to_owned())); position += 1; } rt.sort_pairs(&mut pairs, false, At(0, 27120, 27167))? }; pipeline };
let mut s14 = { let mut pipeline = image.constants[85].clone(); pipeline = { let input = pipeline; let mut out = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27184, 27221))?; let value = input.borrow().get(position).expect("index in list"); let mut s13 = value.int(); if (s13 > (1_i64)) { out.push(value.to_owned()); } position += 1; } V::list(out) }; pipeline = { let input = pipeline; let mut pairs: Vec<(V, V)> = Vec::new(); let mut position = 0_i64; let count = input.borrow().list_count(); while position < count { rt.poll(At(0, 27184, 27221))?; let value = input.borrow().get(position).expect("index in list").to_owned(); pairs.push((value.to_owned(), value)); position += 1; } rt.sort_pairs(&mut pairs, false, At(0, 27184, 27221))? }; pipeline };
return Ok({ let mut items = Vec::with_capacity(14); let item = V::int(image.shape10.field(rt.list_at(s5.borrow(), (0_i64), At(0, 27225, 27235))?, 0, At(0, 27225, 27238))?.int()); items.push(item); let item = V::int(image.shape10.field(rt.list_at(s5.borrow(), (2_i64), At(0, 27240, 27250))?, 0, At(0, 27240, 27253))?.int()); items.push(item); let item = V::int(image.shape10.field(rt.list_at(s7.borrow(), (0_i64), At(0, 27255, 27263))?, 0, At(0, 27255, 27266))?.int()); items.push(item); let item = V::int(image.shape10.field(rt.list_at(s7.borrow(), (2_i64), At(0, 27268, 27276))?, 0, At(0, 27268, 27279))?.int()); items.push(item); let item = V::int(rt.list_int_at(s8.borrow(), (0_i64), At(0, 27281, 27289))?); items.push(item); let item = V::int(rt.list_int_at(s8.borrow(), (2_i64), At(0, 27291, 27299))?); items.push(item); let item = V::int(s10.borrow().list_count()); items.push(item); let item = V::int((image.shape10.field(rt.list_at(s10.borrow(), (0_i64), At(0, 27313, 27320))?, 1, At(0, 27313, 27325))?.text().len() as i64)); items.push(item); let item = V::int(rt.list_int_at(s12.borrow(), (0_i64), At(0, 27338, 27348))?); items.push(item); let item = V::int(rt.list_int_at(s12.borrow(), (1_i64), At(0, 27350, 27360))?); items.push(item); let item = V::int(rt.list_int_at(s12.borrow(), (2_i64), At(0, 27362, 27372))?); items.push(item); let item = V::int(rt.list_int_at(s14.borrow(), (0_i64), At(0, 27374, 27384))?); items.push(item); let item = V::int(s14.borrow().list_int_count()); items.push(item); let item = V::int(len1); items.push(item); V::list(items) });
}

fn xsh_97_problem_of(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(97);
if (s0 < (0_i64)) { return Err::<i64, Exit>(raise("Problem", "Problem", "Small", vec![("value", V::int(rt.sub((0_i64), s0, At(0, 27591, 27593))?)), ("message", image.constants[86].clone())]));
 } else if (s0 > (10_i64)) { return Err::<i64, Exit>(raise("Problem", "Problem", "Big", vec![("value", V::int(s0)), ("message", image.constants[37].clone())]));
 } else if (s0 == (5_i64)) { return Err::<i64, Exit>(raise("Problem", "Problem", "Plain", vec![("message", image.constants[87].clone())]));
 } else { return Ok::<i64, Exit>(rt.mul(s0, (2_i64), At(0, 27723, 27728))?);
 }
unreachable!("a body without a value")
}

fn xsh_98_problem_size(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(98);
return Ok({ let subject = s0.to_owned(); if subject.borrow().error_is("Problem", "Small") && subject.borrow().error_field("value").is_some() && subject.borrow().error_field("message").is_some() { let field2 = subject.borrow().error_field("value").expect("a checked error field"); let mut s2 = field2.borrow().int(); let field3 = subject.borrow().error_field("message").expect("a checked error field"); let mut s3 = field3; { rt.add(s2, (s3.text().len() as i64), At(0, 27854, 27878))? } } else if subject.borrow().error_is("Problem", "Big") && subject.borrow().error_field("value").is_some() && subject.borrow().error_field("message").is_some() { let field4 = subject.borrow().error_field("value").expect("a checked error field"); let mut s4 = field4.borrow().int(); let field5 = subject.borrow().error_field("message").expect("a checked error field"); let mut s5 = field5; { rt.add(rt.mul(s4, (10_i64), At(0, 27933, 27943))?, (s5.text().len() as i64), At(0, 27933, 27962))? } } else { { rt.sub((0_i64), (1_i64), At(0, 27975, 27977))? } } });
}

fn xsh_99_problem_result_size(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(99);
return Ok({ let subject = s0.to_owned(); if let Some(value) = subject.borrow().result_ok(false) { let mut s2 = value.borrow().int(); { s2 } } else if let Some(value) = subject.borrow().result_err(false) && value.borrow().error_is("Problem", "Small") && value.borrow().error_field("value").is_some() { let field3 = value.borrow().error_field("value").expect("a checked error field"); let mut s3 = field3.borrow().int(); { rt.mul(s3, (3_i64), At(0, 28127, 28136))? } } else if let Some(value) = subject.borrow().result_err(false) && value.borrow().error_is("Problem", "Big") && value.borrow().error_field("value").is_some() { let field4 = value.borrow().error_field("value").expect("a checked error field"); let mut s4 = field4.borrow().int(); { rt.mul(s4, (2_i64), At(0, 28173, 28182))? } } else if subject.borrow().result_err(false).is_some() { { rt.sub((0_i64), (7_i64), At(0, 28197, 28199))? } } else { unreachable!("a match that names every variant") } });
}

fn xsh_100_problem_text(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(100);
let mut s3 = { let base = s0.to_owned(); let element = rt.error_field(base.borrow(), "message", At(0, 28280, 28295))?.to_owned(); element };
let mut s4 = { let mut text = String::new(); text.push_str(({ let base = s0.to_owned(); let element = rt.error_field(base.borrow(), "message", At(0, 28313, 28328))?.to_owned(); element }).borrow().text()); text.push_str(s1); V::string(text) };
return Ok(rt.add((s3.text().len() as i64), (s4.text().len() as i64), At(0, 28340, 28377))?);
}

fn xsh_101_case_error_patterns(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(101);
let mut s5 = { let s3 = rt.add(s0, (1_i64), At(0, 28607, 28612))?; { let s4 = V::str(s1); error_value("Problem", "Problem", "Small", vec![("value", V::int(s3)), ("message", s4.clone())]) } };
let mut s8 = { let s6 = s0; { let s7 = image.constants[80].clone(); error_value("Problem", "Problem", "Big", vec![("value", V::int(s6)), ("message", s7.clone())]) } };
let mut s9 = error_value("Problem", "Problem", "Plain", vec![("message", image.constants[88].clone())]);
let mut s10 = { let result = Err::<V, Exit>(raise("Problem", "Problem", "Small", vec![("value", V::int(rt.add(s0, (2_i64), At(0, 28768, 28773))?)), ("message", image.constants[89].clone())])); rt.settle(result)? };
return Ok({ let mut items = Vec::with_capacity(10); let item = V::int({ let a0 = s5.borrow(); rt.enter_call(98); let result = xsh_98_problem_size(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s8.borrow(); rt.enter_call(98); let result = xsh_98_problem_size(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s9.borrow(); rt.enter_call(98); let result = xsh_98_problem_size(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = { let result = { let a0 = s0; rt.enter_call(97); let result = xsh_97_problem_of(rt, image, a0); result.map_err(|exit| rt.left(exit, 97, At(0, 28874, 28887))) }.map(V::int); rt.settle(result)? }; rt.enter_call(99); let result = xsh_99_problem_result_size(rt, image, a0.borrow()); result }?); items.push(item); let item = V::int({ let a0 = { let result = { let a0 = rt.add(s0, (100_i64), At(0, 28921, 28928))?; rt.enter_call(97); let result = xsh_97_problem_of(rt, image, a0); result.map_err(|exit| rt.left(exit, 97, At(0, 28910, 28929))) }.map(V::int); rt.settle(result)? }; rt.enter_call(99); let result = xsh_99_problem_result_size(rt, image, a0.borrow()); result }?); items.push(item); let item = V::int({ let a0 = { let result = { let a0 = (5_i64); rt.enter_call(97); let result = xsh_97_problem_of(rt, image, a0); result.map_err(|exit| rt.left(exit, 97, At(0, 28952, 28965))) }.map(V::int); rt.settle(result)? }; rt.enter_call(99); let result = xsh_99_problem_result_size(rt, image, a0.borrow()); result }?); items.push(item); let item = V::int({ let a0 = { let result = Ok::<V, Exit>(V::int(s0)); rt.settle(result)? }; rt.enter_call(99); let result = xsh_99_problem_result_size(rt, image, a0.borrow()); result }?); items.push(item); let item = V::int({ let a0 = s10.borrow(); rt.enter_call(99); let result = xsh_99_problem_result_size(rt, image, a0); result }?); items.push(item); let item = V::int({ let a0 = s5.borrow(); let a1 = "!"; rt.enter_call(100); let result = xsh_100_problem_text(rt, image, a0, a1); result }?); items.push(item); let item = V::int({ let a0 = s8.borrow(); let a1 = ""; rt.enter_call(100); let result = xsh_100_problem_text(rt, image, a0, a1); result }?); items.push(item); V::list(items) });
}

fn xsh_102_case_path_stores(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(102);
let mut s3 = V::list(vec![{ let f0 = V::int((1_i64)); let f1 = V::str(s1); let f2 = V::empty_list(); image.shape11.record([f2, f1, f0]) }, { let f0 = V::int((2_i64)); let f1 = image.constants[80].clone(); let f2 = image.constants[90].clone(); image.shape11.record([f2, f1, f0]) }]);
{ let key = (1_i64); let value = V::int(rt.add(s0, (10_i64), At(0, 29371, 29377))?); image.shape11.element_store(&mut s3, key, 2, value, At(0, 29354, 29378))?; }
{ let key = (0_i64); let rhs = (1_i64); let mut record = rt.list_at(s3.borrow(), key, At(0, 29380, 29400))?.to_owned(); let old = image.shape11.field(record.borrow(), 2, At(0, 29380, 29400))?.int(); let value = rt.add(old, rhs, At(0, 29380, 29400))?; image.shape11.store(&mut record, 2, V::int(value), At(0, 29380, 29400))?; rt.list_store(&mut s3, key, record, At(0, 29380, 29400))?; }
{ let key = (0_i64); let value = { let mut text = String::new(); text.push_str(s1); text.push_str("!"); V::string(text) }; image.shape11.element_store(&mut s3, key, 1, value, At(0, 29402, 29429))?; }
{ let key = rt.rem(s0, (2_i64), At(0, 29437, 29442))?; let item = V::int(s0); image.shape11.element_push(&mut s3, key, 0, item, At(0, 29431, 29457))?; }
{ let key = (1_i64); let rhs = image.constants[91].clone(); image.shape11.element_extend(&mut s3, key, 0, &rhs, At(0, 29459, 29484))?; }
let mut s4 = image.constants[92].clone();
{ let outer = (0_i64); let inner = (1_i64); let value = V::bool(true); let mut row = rt.list_at(s4.borrow(), outer, At(0, 29531, 29549))?.to_owned(); rt.list_store(&mut row, inner, value, At(0, 29531, 29549))?; rt.list_store(&mut s4, outer, row, At(0, 29531, 29549))?; }
{ let outer = (1_i64); let inner = (1_i64); let value = V::bool(false); let mut row = rt.list_at(s4.borrow(), outer, At(0, 29551, 29570))?.to_owned(); rt.list_store(&mut row, inner, value, At(0, 29551, 29570))?; rt.list_store(&mut s4, outer, row, At(0, 29551, 29570))?; }
return Ok({ let mut items = Vec::with_capacity(8); let item = V::int(image.shape11.field(rt.list_at(s3.borrow(), (0_i64), At(0, 29573, 29581))?, 2, At(0, 29573, 29587))?.int()); items.push(item); let item = V::int(image.shape11.field(rt.list_at(s3.borrow(), (1_i64), At(0, 29589, 29597))?, 2, At(0, 29589, 29603))?.int()); items.push(item); let item = V::int((image.shape11.field(rt.list_at(s3.borrow(), (0_i64), At(0, 29605, 29613))?, 1, At(0, 29605, 29618))?.text().len() as i64)); items.push(item); let item = V::int((image.shape11.field(rt.list_at(s3.borrow(), (1_i64), At(0, 29631, 29639))?, 1, At(0, 29631, 29644))?.text().len() as i64)); items.push(item); let item = V::int(image.shape11.field(rt.list_at(s3.borrow(), (0_i64), At(0, 29657, 29665))?, 0, At(0, 29657, 29671))?.list_int_count()); items.push(item); let item = V::int(image.shape11.field(rt.list_at(s3.borrow(), (1_i64), At(0, 29679, 29687))?, 0, At(0, 29679, 29693))?.list_int_count()); items.push(item); let item = (if rt.list_at(rt.list_at(s4.borrow(), (0_i64), At(0, 29704, 29711))?, (1_i64), At(0, 29704, 29714))?.bool() { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if rt.list_at(rt.list_at(s4.borrow(), (1_i64), At(0, 29736, 29743))?, (1_i64), At(0, 29736, 29746))?.bool() { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); V::list(items) });
}

fn xsh_103_tag_name(rt: &mut Runtime<'_>, image: &Image, s0: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(103);
return Ok({ let subject = V::str(s0); match subject.borrow().text() { "b" => { image.constants[93].clone() }, "c" => { image.constants[94].clone() }, "x" => { image.constants[95].clone() }, _ => { image.constants[24].clone() } } });
}

fn xsh_104_code_of(rt: &mut Runtime<'_>, image: &Image, s0: &str, s1: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(104);
return Ok({ let subject = V::str(s0); match subject.borrow().text() { "big" => { rt.mul(s1, (10_i64), At(0, 30061, 30067))? }, "five" => { rt.sub((0_i64), (5_i64), At(0, 30082, 30084))? }, "small" => { s1 }, _ => { rt.sub((0_i64), (1_i64), At(0, 30097, 30099))? } } });
}

fn xsh_105_case_str_match(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(105);
let mut s3 = { let a0 = rt.slice_value((V::str(s1)).borrow(), Some((0_i64)), Some((1_i64)), At(0, 30183, 30193))?; rt.enter_call(103); let result = xsh_103_tag_name(rt, image, a0.text()); result }?;
let mut s4 = { let subject = V::str(s1); match subject.borrow().text() { "ab" => { (1_i64) }, "xyz" => { (2_i64) }, _ => { (3_i64) } } };
let mut s5 = (0_i64);
{ let list = rt.split(s1, ","); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 30275, 30412))?; position += 1; let mut s6 = value; { let subject = s6.to_owned(); match subject.borrow().text() { "a" => { s5 = { let value = s0; rt.add(s5, value, At(0, 30337, 30348))? };
 }, "b" => { s5 = { let value = rt.mul(s0, (2_i64), At(0, 30370, 30375))?; rt.add(s5, value, At(0, 30361, 30376))? };
 }, _ => { s5 = { let value = (100_i64); rt.add(s5, value, At(0, 30390, 30403))? };
 } } }
 } }
return Ok({ let mut items = Vec::with_capacity(7); let item = V::int((s3.text().len() as i64)); items.push(item); let item = V::int(s4); items.push(item); let item = V::int(s5); items.push(item); let item = V::int({ let a0 = "big"; let a1 = s0; rt.enter_call(104); let result = xsh_104_code_of(rt, image, a0, a1); result }?); items.push(item); let item = V::int({ let a0 = "five"; let a1 = s0; rt.enter_call(104); let result = xsh_104_code_of(rt, image, a0, a1); result }?); items.push(item); let item = V::int({ let a0 = s1; let a1 = s0; rt.enter_call(104); let result = xsh_104_code_of(rt, image, a0, a1); result }?); items.push(item); let item = V::int((({ let a0 = rt.slice_value((V::str(s1)).borrow(), Some((0_i64)), Some((1_i64)), At(0, 30513, 30523))?; rt.enter_call(103); let result = xsh_103_tag_name(rt, image, a0.text()); result }?).borrow().text().len() as i64)); items.push(item); V::list(items) });
}

fn xsh_106_find_limit(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(106);
let mut s3 = (0_i64);
let mut s4 = (0_i64);
loop { rt.poll(At(0, 30687, 30803))?; s4 = { let value = (1_i64); rt.add(s4, value, At(0, 30698, 30708))? };
if (rt.rem(s4, (3_i64), At(0, 30726, 30734))? == (0_i64)) { continue;
 }
s3 = { let value = s4; rt.add(s3, value, At(0, 30744, 30758))? };
if ((s3 > s0) || (s4 >= s1)) { break;
 }
 }
return Ok(rt.add(s3, s4, At(0, 30806, 30818))?);
}

fn xsh_107_count_bytes(rt: &mut Runtime<'_>, image: &Image, s0: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(107);
let mut s2 = (0_i64);
let mut s3 = (0_i64);
loop { rt.poll(At(0, 30893, 31019))?; let mut s4 = V::optional(byte_at(s0, s3));
if s4.borrow().is_null() { break;
 }
s3 = { let value = (1_i64); rt.add(s3, value, At(0, 30963, 30974))? };
if ((s4.clone()).borrow().int() == (32_i64)) { continue;
 }
s2 = { let value = (1_i64); rt.add(s2, value, At(0, 31005, 31016))? };
 }
return Ok(rt.add(rt.mul(s2, (100_i64), At(0, 31022, 31033))?, s3, At(0, 31022, 31041))?);
}

fn xsh_108_early(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(108);
let mut s2 = (0_i64);
let mut s3 = (0_i64);
loop { rt.poll(At(0, 31115, 31279))?; s2 = { let value = rt.add(s0, (1_i64), At(0, 31135, 31140))?; rt.add(s2, value, At(0, 31126, 31141))? };
s3 = { let value = (1_i64); rt.add(s3, value, At(0, 31145, 31156))? };
if (s2 > (7_i64)) { return Ok::<i64, Exit>(rt.add(s2, s3, At(0, 31170, 31183))?);
 }
if (s3 > (100_i64)) { return Err::<i64, Exit>({ let s4 = image.constants[96].clone(); { let s5 = s3; raise("Case", "Case", "Failed", vec![("message", s4), ("code", V::int(s5))]) } });
 }
 }
unreachable!("a body without a value")
}

fn xsh_109_case_loops(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(109);
return Ok(V::list(vec![V::int({ let a0 = s0; let a1 = (10_i64); rt.enter_call(106); let result = xsh_106_find_limit(rt, image, a0, a1); result }?), V::int({ let a0 = s1; rt.enter_call(107); let result = xsh_107_count_bytes(rt, image, a0); result }?), match { let a0 = s0; rt.enter_call(108); let result = xsh_108_early(rt, image, a0); result.map_err(|exit| rt.left(exit, 108, At(0, 31374, 31382))) }.map(V::int) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; V::int(rt.sub((0_i64), (1_i64), At(0, 31386, 31388))?) } }]));
}

fn xsh_110_case_list_concat(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(110);
let mut s3 = V::list(vec![V::int(s0), V::int(rt.add(s0, (1_i64), At(0, 31547, 31552))?)]);
let mut s4 = { let mut items = Vec::new(); { let start = (0_i64); let end = (3_i64); let range = rt.range(start, end, At(0, 31581, 31589))?; for _ in range { rt.poll(At(0, 31572, 31589))?; let item = V::int(rt.sub((0_i64), s0, At(0, 31569, 31571))?); items.push(item); } } V::list(items) };
let mut s5 = rt.list_concat(s3.clone(), s4.borrow());
let mut s6 = V::list(vec![V::int(rt.mul(s0, (2_i64), At(0, 31634, 31639))?)]);
let mut s7 = rt.list_concat(s6.clone(), s5.borrow());
let mut s8 = image.constants[97].clone();
{ let list = V::list(vec![V::str(s1), image.constants[80].clone()]); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 31693, 31768))?; position += 1; let mut s9 = value; let mut s10 = V::list(vec![{ let a0 = s9.text(); rt.text_upper(a0) }]);
s8 = rt.list_concat(s10.clone(), s8.borrow());
 } }
let mut s11 = (if (s0 > (1_i64)) { { s5.clone() } } else { { V::null() } });
let mut s12 = image.constants[98].clone();
let mut s14 = match present(s11.clone()) { None => { let mut items = Vec::new(); { let start = (0_i64); let end = (2_i64); let range = rt.range(start, end, At(0, 31888, 31896))?; for _ in range { rt.poll(At(0, 31879, 31896))?; let item = V::int(rt.sub((0_i64), (1_i64), At(0, 31876, 31878))?); items.push(item); } } V::list(items) }, Some(value) => { let s13 = value; s13.clone() } };
let mut s15 = rt.list_concat(s14.clone(), s12.borrow());
return Ok({ let mut items = Vec::with_capacity(8); let item = V::int(s5.borrow().list_int_count()); items.push(item); let item = V::int(rt.list_int_at(s7.borrow(), (0_i64), At(0, 31942, 31951))?); items.push(item); let item = V::int(rt.list_int_at(s7.borrow(), (1_i64), At(0, 31953, 31962))?); items.push(item); let item = V::int((rt.list_at(s8.borrow(), (0_i64), At(0, 31964, 31972))?.text().len() as i64)); items.push(item); let item = V::int((rt.list_at(s8.borrow(), (2_i64), At(0, 31985, 31993))?.text().len() as i64)); items.push(item); let item = V::int(s15.borrow().list_int_count()); items.push(item); let item = V::int(rt.list_int_at(s15.borrow(), (0_i64), At(0, 32020, 32029))?); items.push(item); let item = V::int(rt.from_end(s15.borrow(), 1, At(0, 32031, 32041))?.int()); items.push(item); V::list(items) });
}

fn xsh_111_case_const_tags(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(111);
let len1 = (s1.len() as i64);
let mut s3 = (if (s0 > (0_i64)) { { image.constants[99].clone() } } else { { rt.list_at(image.constants[100].borrow(), rt.rem(len1, (2_i64), At(0, 32166, 32185))?, At(0, 32154, 32186))?.to_owned() } });
let mut s4 = (if same(s3.borrow(), image.constants[101].borrow()) { { image.constants[11].clone() } } else { { image.constants[102].clone() } });
return Ok(V::list(vec![{ let a0 = image.constants[103].borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result }?, { let a0 = s3.borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result }?, s4]));
}

fn xsh_112_byte_shift(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(112);
return Ok((rt.word_shr(s0, rt.mul(s1, (8_i64), At(0, 32375, 32384))?, At(0, 32360, 32385))? & (255_i64)));
}

fn xsh_113_byte_width(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(113);
if (s0 < (0_i64)) { return Ok((1_i64));
 } else { return Ok((2_i64));
 }
unreachable!("a body without a value")
}

fn xsh_114_case_bytes_computed(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(114);
let mut s4 = match { let a0 = { let mut items = Vec::new(); { let start = (0_i64); let end = (4_i64); let range = rt.range(start, end, At(0, 32694, 32702))?; for value in range { rt.poll(At(0, 32681, 32702))?; let mut s3 = value; let item = V::int({ let a0 = s0; let a1 = s3; rt.enter_call(112); let result = xsh_112_byte_shift(rt, image, a0, a1); result }?); items.push(item); } } V::list(items) }; rt.bytes_from_ints(a0.borrow(), At(0, 32643, 32704)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } };
let mut s6 = { let a0 = { let mut items = Vec::new(); { let start = (0_i64); let end = (2_i64); let range = rt.range(start, end, At(0, 32790, 32798))?; for value in range { rt.poll(At(0, 32777, 32798))?; let mut s5 = value; let item = match rt.bytes_pack_le(rt.add(s0, s5, At(0, 32755, 32764))?, (2_i64), At(0, 32741, 32768)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[104].clone() } }; items.push(item); } } V::list(items) }; rt.bytes_concat(a0.borrow(), At(0, 32727, 32800))? };
let mut s7 = match { let a0 = { let left = { let a0 = s0; rt.enter_call(113); let result = xsh_113_byte_width(rt, image, a0); result }?; let right = (1_i64); rt.add(left, right, At(0, 32827, 32844))? }; rt.bytes_zero(a0, At(0, 32816, 32845)) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 32816, 32846))) };
let mut s9 = match { let a0 = s6.clone(); let a1 = { let left = { let a0 = s0; rt.enter_call(113); let result = xsh_113_byte_width(rt, image, a0); result }?; let right = (1_i64); rt.sub(left, right, At(0, 32888, 32905))? }; let a2 = match rt.bytes_pack_le((1_i64), (1_i64), At(0, 32907, 32926)) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } }; rt.bytes_with(a0.borrow(), a1, a2.borrow(), At(0, 32863, 32934)) } { None => image.constants[68].clone(), Some(value) => { let s8 = value; s8.clone() } };
let mut s11 = match { let a0 = s6.clone(); let a1 = { let a0 = s0; rt.enter_call(113); let result = xsh_113_byte_width(rt, image, a0); result }?; let a2 = { let a0 = s0; rt.enter_call(113); let result = xsh_113_byte_width(rt, image, a0); result }?; rt.bytes_read_le(a0.borrow(), a1, a2) } { None => rt.sub((0_i64), (1_i64), At(0, 33010, 33012))?, Some(value) => { let s10 = value; s10 } };
let mut s12 = (if (s1 == "") { { image.constants[36].clone() } } else { { image.constants[37].clone() } });
let mut s13 = match { let a0 = s0; let a1 = { let a0 = s0; rt.enter_call(113); let result = xsh_113_byte_width(rt, image, a0); result }?; let a2 = s12.clone(); rt.bytes_pack_signed(a0, a1, a2.text(), At(0, 33084, 33126)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[68].clone() } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(8); let item = V::int(s4.borrow().bytes_count()); items.push(item); let item = V::int(s6.borrow().bytes_count()); items.push(item); let item = V::int(s7.borrow().bytes_count()); items.push(item); let item = V::int(s9.borrow().bytes_count()); items.push(item); let item = V::int(s11); items.push(item); let item = V::int(s13.borrow().bytes_count()); items.push(item); let item = match rt.byte_at(s4.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (2_i64), At(0, 33238, 33240))?), Some(value) => { let s14 = value; V::int(s14) } }; items.push(item); let item = match rt.byte_at(s9.borrow(), (1_i64)) { None => V::int(rt.sub((0_i64), (3_i64), At(0, 33264, 33266))?), Some(value) => { let s15 = value; V::int(s15) } }; items.push(item); V::list(items) });
}

fn xsh_115_case_result_patterns(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(115);
let mut s4 = { let subject = rt.parse_int_result(s1, At(0, 33476, 33492)); match subject.borrow().result_ok(false) { Some(value) => { let mut s3 = value.borrow().int(); { s3 } }, None => { { rt.sub((0_i64), (1_i64), At(0, 33510, 33512))? } } } };
let mut s6 = { let subject = { let result = { let endian = image.constants[36].clone(); rt.bytes_pack_signed(s0, (2_i64), endian.text(), At(0, 33548, 33581)) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s5 = value; { s5.borrow().bytes_count() } }, None => { { rt.sub((0_i64), (7_i64), At(0, 33604, 33606))? } } } };
let mut s7 = rt.sub((0_i64), (8_i64), At(0, 33625, 33627))?;
{ let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((300_i64))])).borrow(), At(0, 33648, 33673)); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s8 = value; s7 = s8.borrow().bytes_count();
 }, None => {  } } }
let mut s10 = { let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(rt.add(s0, (1_i64), At(0, 33755, 33760))?), V::int((2_i64))])).borrow(), At(0, 33738, 33765)); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s9 = value; { s9.borrow().bytes_count() } }, None => { { rt.sub((0_i64), (9_i64), At(0, 33788, 33790))? } } } };
let mut s13 = match present(match rt.bytes_with(image.constants[105].borrow(), (1_i64), image.constants[67].borrow(), At(0, 33807, 33842)) { None => V::null(), Some(value) => { let s11 = value; V::optional(rt.byte_at(s11.borrow(), (1_i64))) } }) { None => rt.sub((0_i64), (10_i64), At(0, 33858, 33861))?, Some(value) => { let s12 = value.borrow().int(); s12 } };
return Ok::<V, Exit>({ let mut items = Vec::with_capacity(5); let item = V::int(s4); items.push(item); let item = V::int(s6); items.push(item); let item = V::int(s7); items.push(item); let item = V::int(s10); items.push(item); let item = V::int(s13); items.push(item); V::list(items) });
}

fn xsh_116_case_result_propagate(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(116);
let len1 = (s1.len() as i64);
return { let subject = { let result = rt.bytes_from_ints((V::list(vec![V::int(s0), V::int((200_i64))])).borrow(), At(0, 33997, 34022)); rt.settle(result)? }; if let Some(value) = subject.borrow().result_ok(false) { let mut s3 = value; { Ok::<V, Exit>(V::list(vec![V::int(s3.borrow().bytes_count()), V::int(len1)])) } } else if let Some(value) = subject.borrow().result_err(false) { let mut s4 = value; { Err::<V, Exit>({ let error = s4; raise_value(error) }) } } else { unreachable!("a match that names every variant") } };
}

fn xsh_117_case_result_statements(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(117);
let mut s5 = { let subject = { let result = { let endian = image.constants[36].clone(); rt.bytes_pack_signed(s0, (2_i64), endian.text(), At(0, 34209, 34242)) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s3 = value; { V::list(vec![V::int(s3.borrow().bytes_count()), match rt.byte_at(s3.borrow(), (0_i64)) { None => V::int(rt.sub((0_i64), (1_i64), At(0, 34277, 34279))?), Some(value) => { let s4 = value; V::int(s4) } }]) } }, None => { { V::list(vec![V::int(rt.sub((0_i64), (1_i64), At(0, 34291, 34293))?)]) } } } };
{ let subject = rt.parse_int_result(s1, At(0, 34318, 34334)); match subject.borrow().result_ok(false) { Some(value) => { let mut s6 = value.borrow().int(); { let item = V::int(rt.mul(s6, (2_i64), At(0, 34349, 34358))?); rt.list_push(&mut s5, item); }
 }, None => { { let item = V::int(rt.sub((0_i64), (2_i64), At(0, 34383, 34385))?); rt.list_push(&mut s5, item); }
 } } }
{ let subject = V::int(s0); if same(subject.borrow(), (V::int((0_i64))).borrow()) { { let item = V::int((100_i64)); rt.list_push(&mut s5, item); }
 } else if same(subject.borrow(), (V::int((1_i64))).borrow()) { { let item = V::int((200_i64)); rt.list_push(&mut s5, item); }
 } else { { let item = V::int(rt.add((300_i64), s0, At(0, 34467, 34474))?); rt.list_push(&mut s5, item); }
 } }
return Ok(s5);
}

fn xsh_118_case_for_enumerate(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(118);
let mut s4 = { let mut items = Vec::new(); { let start = (0_i64); let end = (4_i64); let range = rt.range(start, end, At(0, 34634, 34642))?; for value in range { rt.poll(At(0, 34621, 34642))?; let mut s3 = value; let item = { let f0 = V::str(s1); let f1 = V::int(rt.add(s0, s3, At(0, 34610, 34619))?); image.shape10.record([f1, f0]) }; items.push(item); } } V::list(items) };
let mut s5 = V::list(vec![V::int(s0)]);
{ let list = s4.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 34662, 34740))?; let mut s6 = position; position += 1; let mut s7 = value.to_owned(); { let item = V::int(rt.add(rt.mul(s6, image.shape10.field(s7.borrow(), 0, At(0, 34707, 34713))?.int(), At(0, 34699, 34713))?, (image.shape10.field(s7.borrow(), 1, At(0, 34716, 34724))?.text().len() as i64), At(0, 34699, 34735))?); rt.list_push(&mut s5, item); }
 } }
{ let list = image.constants[106].borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 34743, 34817))?; let mut s8 = position; position += 1; let mut s9 = value.to_owned(); { let item = V::int(rt.add(s8, (s9.text().len() as i64), At(0, 34789, 34812))?); rt.list_push(&mut s5, item); }
 } }
return Ok(s5);
}

fn xsh_119_case_for_enumerate_break(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(119);
let len1 = (s1.len() as i64);
let mut s3 = len1;
{ let list = V::list(vec![V::int(s0), V::int(rt.add(s0, (1_i64), At(0, 34941, 34946))?), V::int(rt.add(s0, (2_i64), At(0, 34948, 34953))?), V::int(rt.add(s0, (3_i64), At(0, 34955, 34960))?)]); let mut position = 0; while let Some(value) = list.borrow().get_int(position) { rt.poll(At(0, 34917, 35023))?; let mut s4 = position; position += 1; let mut s5 = value; if (s4 == (2_i64)) { continue;
 }
s3 = { let value = rt.mul(s4, s5, At(0, 35006, 35019))?; rt.add(s3, value, At(0, 34997, 35020))? };
 } }
{ let list = image.constants[107].borrow(); let mut position = 0; while let Some(value) = list.get_int(position) { rt.poll(At(0, 35026, 35117))?; let mut s6 = position; position += 1; let mut s7 = value; if (s6 == (1_i64)) { break;
 }
s3 = { let value = rt.add(s6, s7, At(0, 35100, 35113))?; rt.add(s3, value, At(0, 35091, 35114))? };
 } }
return Ok(s3);
}

fn xsh_120_case_for_map(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(120);
let len1 = (s1.len() as i64);
let mut s3 = V::list(vec![V::int(s0), V::int(len1)]);
{ let entries = rt.map_entries(image.constants[108].borrow()); for (key, value) in entries { rt.poll(At(0, 35216, 35300))?; let mut s4 = key; let mut s5 = value.borrow().int(); { let item = V::int(rt.add(rt.add(rt.mul((s4.text().len() as i64), (100_i64), At(0, 35263, 35283))?, s5, At(0, 35263, 35291))?, s0, At(0, 35263, 35295))?); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[109].borrow()); for (key, value) in entries { rt.poll(At(0, 35303, 35386))?; let mut s6 = key; let mut s7 = value.borrow().int(); { let item = V::int(rt.add(rt.mul(s7, (1000_i64), At(0, 35352, 35364))?, (s6.text().len() as i64), At(0, 35352, 35381))?); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[110].borrow()); for (key, value) in entries { rt.poll(At(0, 35389, 35458))?; let mut s8 = key;  { let item = V::int((s8.text().len() as i64)); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[111].borrow()); for (key, value) in entries { rt.poll(At(0, 35461, 35523))?;  let mut s9 = value.borrow().int(); { let item = V::int(s9); rt.list_push(&mut s3, item); }
 } }
return Ok(s3);
}

fn xsh_121_case_method_results(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(121);
let mut s3 = image.constants[61].clone();
let mut s4 = V::empty_list();
let mut s5 = image.constants[62].clone();
{ let item = (if { let a0 = s5.borrow(); let a1 = image.constants[75].borrow(); rt.bytes_starts_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s4, item); }
{ let item = (if { let a0 = s5.borrow(); let a1 = image.constants[112].borrow(); rt.bytes_starts_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s4, item); }
{ let item = (if { let a0 = s5.borrow(); let a1 = image.constants[112].borrow(); rt.bytes_ends_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s5.borrow(); let a1 = image.constants[59].borrow(); rt.bytes_find(a0, a1, 0_i64) } { None => V::int(rt.sub((0_i64), (1_i64), At(0, 35939, 35941))?), Some(value) => { let s6 = value; V::int(s6) } }; rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s5.borrow(); let a1 = image.constants[59].borrow(); let a2 = (3_i64); rt.bytes_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (1_i64), At(0, 35983, 35985))?), Some(value) => { let s10 = value; V::int(s10) } }; rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s5.borrow(); let a1 = image.constants[113].borrow(); rt.bytes_find(a0, a1, 0_i64) } { None => V::int(rt.sub((0_i64), (1_i64), At(0, 36017, 36019))?), Some(value) => { let s11 = value; V::int(s11) } }; rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s5.borrow(); let a1_value = V::bytes(s1.as_bytes()); let a1 = a1_value.borrow(); let a2 = s0; rt.bytes_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (2_i64), At(0, 36077, 36079))?), Some(value) => { let s15 = value; V::int(s15) } }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = { let a0 = s3.borrow(); let a1 = s0; rt.list_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s16 = value.borrow().int(); { V::int(s16) } }, None => { { V::int(rt.sub((0_i64), (1_i64), At(0, 36140, 36142))?) } } } }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = { let a0 = s3.borrow(); let a1 = (2_i64); rt.list_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s17 = value.borrow().int(); { V::int(s17) } }, None => { { V::int(rt.sub((0_i64), (1_i64), At(0, 36205, 36207))?) } } } }; rt.list_push(&mut s4, item); }
{ let subject = { let result = { let a0 = s3.borrow(); let a1 = rt.add(s0, (1_i64), At(0, 36242, 36247))?; rt.list_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s18 = value.borrow().int(); { let item = V::int(s18); rt.list_push(&mut s4, item); }
 }, None => {  } } }
let mut s19 = match { let a0 = s3.borrow(); let a1 = (1_i64); rt.list_get(a0, a1) }.map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 36283, 36296))) };
{ let item = V::int(s19); rt.list_push(&mut s4, item); }
let mut s20 = V::empty_map();
{ let key = (1_i64); let value = V::int((7_i64)); rt.int_map_store(&mut s20, key, value); }
{ let key = (2_i64); let value = V::int(s0); rt.int_map_store(&mut s20, key, value); }
{ let item = match image.constants[114].borrow().text_entry("a") { Some(value) => value.to_owned(), None => V::int(rt.sub((0_i64), (3_i64), At(0, 36415, 36417))?) }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = { let a0 = image.constants[115].borrow(); let a1 = "zz"; rt.text_map_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s21 = value.borrow().int(); { V::int(s21) } }, None => { { V::int(rt.sub((0_i64), (4_i64), At(0, 36488, 36490))?) } } } }; rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s20.borrow(); let a1 = (2_i64); rt.int_map_get(a0, a1) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 36504, 36518))) }; rt.list_push(&mut s4, item); }
{ let item = { let subject = { let result = { let a0 = s20.borrow(); let a1 = (9_i64); rt.int_map_get(a0, a1) }; rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s22 = value.borrow().int(); { V::int(s22) } }, None => { { V::int(rt.sub((0_i64), (5_i64), At(0, 36580, 36582))?) } } } }; rt.list_push(&mut s4, item); }
{ let item = V::int(((match { let a0 = image.constants[116].borrow(); let a1 = "ab"; rt.text_map_get(a0, a1) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 36596, 36611))) }).borrow().text().len() as i64)); rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s1; let a1 = "a"; let a2 = s0; rt.text_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (6_i64), At(0, 36663, 36665))?), Some(value) => { let s26 = value; V::int(s26) } }; rt.list_push(&mut s4, item); }
{ let item = match { let a0 = s1; let a1 = "a"; let a2 = (2_i64); rt.text_find(a0, a1, a2) } { None => V::int(rt.sub((0_i64), (6_i64), At(0, 36705, 36707))?), Some(value) => { let s30 = value; V::int(s30) } }; rt.list_push(&mut s4, item); }
{ let item = V::int((({ let a0 = s5.borrow(); rt.bytes_hex(a0) }).borrow().text().len() as i64)); rt.list_push(&mut s4, item); }
{ let item = V::int((({ let a0 = s1; let a1 = "a"; let a2 = "xy"; rt.text_replace(a0, a1, a2) }).borrow().text().len() as i64)); rt.list_push(&mut s4, item); }
return Ok::<V, Exit>(s4);
}

fn xsh_123_case_hybrid_recursive(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(123);
let len1 = (s1.len() as i64);
return Ok({ let left = { let a0 = V::int((if (s0 > (20_i64)) { { (20_i64) } } else { { s0 } })); rt.enter_call(122); let result = rt.call_interpreted(BOUNDARIES_123[0], vec![a0], At(0, 37087, 37132)); result.map(|value| value.borrow().int()) }?; let right = len1; rt.add(left, right, At(0, 37087, 37150))? });
}

fn xsh_125_case_hybrid_construct(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(125);
return Ok({ let left = { let left = { let a0 = V::str(s1); rt.enter_call(124); let result = rt.call_interpreted(BOUNDARIES_125[0], vec![a0], At(0, 37341, 37365)); result.map(|value| value.borrow().int()) }?; let right = (10_i64); rt.mul(left, right, At(0, 37341, 37370))? }; let right = s0; rt.add(left, right, At(0, 37341, 37374))? });
}

fn xsh_126_hybrid_forward(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(126);
return Ok({ let left = { let a0 = V::str(s1); rt.enter_call(124); let result = rt.call_interpreted(BOUNDARIES_126[0], vec![a0], At(0, 37428, 37452)); result.map(|value| value.borrow().int()) }?; let right = s0; rt.add(left, right, At(0, 37428, 37456))? });
}

fn xsh_127_case_hybrid_transitive(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(127);
return Ok({ let left = { let a0 = s0; let a1 = s1; rt.enter_call(126); let result = xsh_126_hybrid_forward(rt, image, a0, a1); result }?; let right = (2_i64); rt.mul(left, right, At(0, 37518, 37545))? });
}

fn xsh_129_case_hybrid_result(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(129);
{ let subject = { let result = { let a0 = V::int(s0); let a1 = V::str(s1); rt.enter_call(128); let result = rt.call_interpreted(BOUNDARIES_129[0], vec![a0, a1], At(0, 37833, 37855)); result.map(|value| value.borrow().int()) }.map(V::int); rt.settle(result)? }; match subject.borrow().result_ok(false) { Some(value) => { let mut s3 = value.borrow().int(); return Ok::<i64, Exit>(rt.mul(s3, (2_i64), At(0, 37861, 37870))?);
 }, None => { return Err::<i64, Exit>({ let s4 = image.constants[117].clone(); { let s5 = s0; raise("Case", "Case", "Failed", vec![("message", s4), ("code", V::int(s5))]) } });
 } } }
unreachable!("a body without a value")
}

fn xsh_130_case_hybrid_propagate(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(130);
return Ok::<i64, Exit>({ let left = match { let a0 = V::int(s0); let a1 = V::str(s1); rt.enter_call(128); let result = rt.call_interpreted(BOUNDARIES_130[0], vec![a0, a1], At(0, 37997, 38019)); result.map(|value| value.borrow().int()) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 37997, 38020))) }; let right = (1_i64); rt.add(left, right, At(0, 37997, 38024))? });
}

fn xsh_132_case_hybrid_nested(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(132);
return { let a0 = V::int(s0); let a1 = V::str(s1); rt.enter_call(131); let result = rt.call_interpreted(BOUNDARIES_132[0], vec![a0, a1], At(0, 38228, 38258)); result.map(|value| value.borrow().int()) };
}

fn xsh_134_case_hybrid_handled(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(134);
let mut s3 = { let a0 = V::int(s0); let a1 = V::str(s1); rt.enter_call(133); let result = rt.call_interpreted(BOUNDARIES_134[0], vec![a0, a1], At(0, 38545, 38568)); result.map(|value| value.borrow().int()) }?;
if (s0 < (0_i64)) { return Err::<i64, Exit>({ let s4 = image.constants[118].clone(); { let s5 = s3; raise("Case", "Case", "Failed", vec![("message", s4), ("code", V::int(s5))]) } });
 }
return Ok::<i64, Exit>(s3);
}

fn xsh_137_case_hybrid_defer(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(137);
return Ok::<i64, Exit>({ let left = match { let a0 = V::int(s0); let a1 = V::str(s1); rt.enter_call(136); let result = rt.call_interpreted(BOUNDARIES_137[0], vec![a0, a1], At(0, 39149, 39173)); result.map(|value| value.borrow().int()) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 39149, 39174))) }; let right = (1_i64); rt.add(left, right, At(0, 39149, 39178))? });
}

fn xsh_138_case_let_discard(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(138);
let len1 = (s1.len() as i64);
let _ = ();
let _ = (if (s0 > (0_i64)) { { (1_i64) } } else { { (2_i64) } });
let _ = match rt.bytes_zero((if (s0 < (0_i64)) { { (0_i64) } } else { { (2_i64) } }), At(0, 39379, 39416)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 39379, 39417))) };
let _ = { let result = { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 39428, 39438))) }.map(V::int); rt.settle(result)? };
let mut s3 = len1;
if (s0 > (3_i64)) { let _ = { let s4 = V::str(s1); { let s5 = s0; error_value("Case", "Case", "Failed", vec![("message", s4.clone()), ("code", V::int(s5))]) } };
s3 = { let value = (5_i64); rt.add(s3, value, At(0, 39527, 39537))? };
 }
let _ = rt.split(s1, ",");
if (s0 == (1_i64)) { let _ = match { let a0 = s0; rt.enter_call(1); let result = xsh_1_checked(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 39588, 39598))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 39588, 39599))) };
s3 = { let value = (200_i64); rt.add(s3, value, At(0, 39601, 39613))? };
 }
return Ok::<i64, Exit>(rt.add(s3, s0, At(0, 39621, 39630))?);
}

fn xsh_139_default_total(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: R<'_>, s2: R<'_>, s3: R<'_>, s4: R<'_>, s5: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(139);
let l1 = s1.int_list();
let len1 = l1.len();


return Ok({ let left = { let left = { let left = { let left = { let left = { let left = rt.add(rt.add(rt.add(image.shape12.field(s0, 1, At(0, 39980, 39993))?.int(), (image.shape12.field(s0, 4, At(0, 39996, 40009))?.text().len() as i64), At(0, 39980, 40020))?, image.shape12.field(s0, 3, At(0, 40023, 40036))?.list_int_count(), At(0, 39980, 40042))?, image.shape12.field(s0, 2, At(0, 40045, 40058))?.count(), At(0, 39980, 40064))?; let right = (({ let a0 = image.shape12.field(s0, 0, At(0, 40077, 40091))?; rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result }?).borrow().text().len() as i64); rt.add(left, right, At(0, 39980, 40103))? }; let right = len1; rt.add(left, right, At(0, 39980, 40117))? }; let right = s2.count(); rt.add(left, right, At(0, 39980, 40131))? }; let right = ((match present(s3.to_owned()) { None => image.constants[24].clone(), Some(value) => { let s7 = value; s7 } }).borrow().text().len() as i64); rt.add(left, right, At(0, 39980, 40157))? }; let right = (({ let a0 = s4; rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result }?).borrow().text().len() as i64); rt.add(left, right, At(0, 39980, 40188))? }; let right = s5; rt.add(left, right, At(0, 39980, 40195))? });
}

fn xsh_140_case_defaults(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(140);
let mut s3 = { let a0 = { let f0 = image.constants[124].clone(); let f1 = V::int((3_i64)); let f2 = V::empty_map(); let f3 = V::empty_list(); let f4 = image.constants[125].clone(); let f5 = V::null(); image.shape12.record([f0, f1, f2, f3, f4, f5]) }; let a1 = image.constants[49].borrow(); let a2 = V::empty_map(); let a3 = V::null(); let a4 = image.constants[122].borrow(); let a5 = (1_i64); rt.enter_call(139); let result = xsh_139_default_total(rt, image, a0.borrow(), a1, a2.borrow(), a3.borrow(), a4, a5); result }?;
let mut s4 = V::empty_map();
{ let key = s1; let value = V::int(s0); rt.text_map_store(&mut s4, key, value); }
let mut s5 = { let a0 = { let f0 = V::int(s0); let f1 = V::str(s1); let f2 = V::list(vec![V::int(s0)]); let f3 = s4.clone(); let f4 = image.constants[126].clone(); let f5 = V::null(); image.shape12.record([f4, f0, f3, f2, f1, f5]) }; let a1 = V::list(vec![V::int(s0), V::int(rt.add(s0, (1_i64), At(0, 40487, 40492))?)]); let a2 = s4.borrow(); let a3 = V::null(); let a4 = image.constants[127].borrow(); let a5 = s0; rt.enter_call(139); let result = xsh_139_default_total(rt, image, a0.borrow(), a1.borrow(), a2, a3.borrow(), a4, a5); result }?;
let mut s7 = { let a0 = { let f0 = image.constants[124].clone(); let f1 = V::int((3_i64)); let f2 = V::empty_map(); let f3 = V::empty_list(); let f4 = image.constants[125].clone(); let f5 = V::null(); image.shape12.record([f0, f1, f2, f3, f4, f5]) }; let a1 = image.constants[49].borrow(); let a2 = V::empty_map(); let a3 = V::str(s1); let a4 = image.constants[122].borrow(); let a5 = (1_i64); rt.enter_call(139); let result = xsh_139_default_total(rt, image, a0.borrow(), a1, a2.borrow(), a3.borrow(), a4, a5); result }?;
let mut s10 = { let a0 = { let f0 = image.constants[128].clone(); let f1 = image.constants[129].clone(); let f2 = V::int((3_i64)); let f3 = V::empty_map(); let f4 = V::empty_list(); let f5 = V::null(); image.shape12.record([f1, f2, f3, f4, f0, f5]) }; let a1 = image.constants[49].borrow(); let a2 = V::empty_map(); let a3 = V::null(); let a4 = image.constants[122].borrow(); let a5 = s0; rt.enter_call(139); let result = xsh_139_default_total(rt, image, a0.borrow(), a1, a2.borrow(), a3.borrow(), a4, a5); result }?;
return Ok(V::list(vec![V::int(s3), V::int(s5), V::int(s7), V::int(s10)]));
}

fn xsh_141_case_str_map_index(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(141);
let len1 = (s1.len() as i64);
let mut s3 = V::empty_map();
{ let key = "a"; let value = V::int(s0); rt.text_map_store(&mut s3, key, value); }
{ let key = s1; let value = V::int(len1); rt.text_map_store(&mut s3, key, value); }
{ let key = "b"; let value = V::int(rt.add(s0, (1_i64), At(0, 40948, 40953))?); rt.text_map_store(&mut s3, key, value); }
let mut s4 = V::empty_map();
{ let key = s1; let value = { let f0 = V::str(s1); let f1 = V::int(s0); image.shape10.record([f1, f0]) }; rt.text_map_store(&mut s4, key, value); }
let mut s5 = rt.text_at(s4.borrow(), s1, At(0, 41030, 41040))?.to_owned();
if ((s0 == (2_i64)) && (s1 == "")) { return Ok(V::list(vec![V::int(rt.text_at(s3.borrow(), "missing", At(0, 41051, 41068))?.int()), V::int(image.shape10.field(s5.borrow(), 0, At(0, 41070, 41076))?.int())]));
 }
return Ok({ let mut items = Vec::with_capacity(6); let item = V::int(rt.text_at(s3.borrow(), "a", At(0, 41108, 41119))?.int()); items.push(item); let item = V::int(rt.text_at(s3.borrow(), s1, At(0, 41121, 41133))?.int()); items.push(item); let item = V::int(rt.text_at(s3.borrow(), "b", At(0, 41135, 41146))?.int()); items.push(item); let item = V::int(image.shape10.field(s5.borrow(), 0, At(0, 41148, 41154))?.int()); items.push(item); let item = V::int((image.shape10.field(s5.borrow(), 1, At(0, 41156, 41164))?.text().len() as i64)); items.push(item); let item = V::int(image.shape10.field(rt.text_at(s4.borrow(), s1, At(0, 41177, 41187))?, 0, At(0, 41177, 41190))?.int()); items.push(item); V::list(items) });
}

fn xsh_142_case_partial_targets(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(142);
let len1 = (s1.len() as i64);
let mut s3 = V::list(vec![V::int(s0), V::int(len1)]);
{ let entries = rt.map_entries(image.constants[130].borrow()); for (key, value) in entries { rt.poll(At(0, 41356, 41416))?; let mut s4 = key;  { let item = V::int((s4.text().len() as i64)); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[131].borrow()); for (key, value) in entries { rt.poll(At(0, 41419, 41476))?;  let mut s5 = value.borrow().int(); { let item = V::int(s5); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[132].borrow()); for (key, value) in entries { rt.poll(At(0, 41479, 41546))?; let mut s6 = key;  { let item = V::int(rt.mul((s6.text().len() as i64), (10_i64), At(0, 41523, 41543))?); rt.list_push(&mut s3, item); }
 } }
{ let entries = rt.map_entries(image.constants[133].borrow()); for (key, value) in entries { rt.poll(At(0, 41549, 41610))?;  let mut s7 = value.borrow().int(); { let item = V::int(rt.mul(s7, (100_i64), At(0, 41595, 41607))?); rt.list_push(&mut s3, item); }
 } }
return Ok(s3);
}

fn xsh_143_call_name(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(143);
if (s0 < (0_i64)) { return Ok(image.constants[58].clone());
 } else if (s1 == "") { return Ok(image.constants[50].clone());
 } else { return Ok(rt.byte_slice(s1, (0_i64), (1_i64), At(0, 41717, 41738))?);
 }
unreachable!("a body without a value")
}

fn xsh_144_call_num(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(144);
return Ok((s0 & (3_i64)));
}

fn xsh_145_case_membership_calls(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(145);
let mut s3 = rt.split(s1, ",");
let mut s4 = V::list(vec![V::int({ let a0 = s0; rt.enter_call(144); let result = xsh_144_call_num(rt, image, a0); result }?), V::int({ let a0 = rt.add(s0, (1_i64), At(0, 41996, 42001))?; rt.enter_call(144); let result = xsh_144_call_num(rt, image, a0); result }?)]);
return Ok({ let mut items = Vec::with_capacity(5); let item = (if { let a0_value = { let a0 = s0; let a1 = s1; rt.enter_call(143); let result = xsh_143_call_name(rt, image, a0, a1); result }?; let a0 = a0_value.borrow(); let a1 = s3.borrow(); rt.member(a0, a1, At(0, 42010, 42037))? } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if !{ let a0_value = { let a0 = rt.add(s0, (1_i64), At(0, 42069, 42074))?; let a1 = s1; rt.enter_call(143); let result = xsh_143_call_name(rt, image, a0, a1); result }?; let a0 = a0_value.borrow(); let a1 = s3.borrow(); rt.member(a0, a1, At(0, 42059, 42094))? } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0_value = { let a0 = s0; let a1 = s1; rt.enter_call(143); let result = xsh_143_call_name(rt, image, a0, a1); result }?; let a0 = a0_value.borrow(); let a1 = image.constants[134].borrow(); rt.member(a0, a1, At(0, 42116, 42150))? } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if !{ let a0_value = { let a0 = rt.add(s0, (1_i64), At(0, 42182, 42187))?; let a1 = s1; rt.enter_call(143); let result = xsh_143_call_name(rt, image, a0, a1); result }?; let a0 = a0_value.borrow(); let a1 = image.constants[135].borrow(); rt.member(a0, a1, At(0, 42172, 42214))? } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0_value = V::int({ let a0 = rt.add(s0, (2_i64), At(0, 42245, 42250))?; rt.enter_call(144); let result = xsh_144_call_num(rt, image, a0); result }?); let a0 = a0_value.borrow(); let a1 = s4.borrow(); rt.member(a0, a1, At(0, 42236, 42262))? } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); V::list(items) });
}

fn xsh_146_case_nested_stores(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(146);
let mut s3 = { let f0 = { let f0 = V::int(s0); let f1 = V::list(vec![V::int(s0)]); let f2 = V::empty_map(); image.shape14.record([f0, f1, f2]) }; let f1 = V::empty_map(); let f2 = V::str(s1); image.shape13.record([f0, f2, f1]) };
let mut s4 = s3.clone();
{ let mut t0 = image.shape13.field(s3.borrow(), 0, At(0, 42661, 42688))?.to_owned(); { let value = V::int(rt.add(s0, (10_i64), At(0, 42681, 42687))?); image.shape14.store(&mut t0, 0, value, At(0, 42661, 42688))?; } image.shape13.store(&mut s3, 0, t0, At(0, 42661, 42688))?; }
{ let mut t1 = image.shape13.field(s3.borrow(), 0, At(0, 42690, 42719))?.to_owned(); { let item = V::int(rt.add(s0, (1_i64), At(0, 42712, 42717))?); image.shape14.push(&mut t1, 1, item, At(0, 42690, 42719))?; } image.shape13.store(&mut s3, 0, t1, At(0, 42690, 42719))?; }
{ let mut t2 = image.shape13.field(s3.borrow(), 0, At(0, 42721, 42747))?.to_owned(); { let mut t3 = image.shape14.field(t2.borrow(), 1, At(0, 42721, 42747))?.to_owned(); { let key = (0_i64); let rhs = (3_i64); let old = rt.list_at(t3.borrow(), key, At(0, 42721, 42747))?.int(); let value = rt.add(old, rhs, At(0, 42721, 42747))?; rt.list_store(&mut t3, key, V::int(value), At(0, 42721, 42747))?; } image.shape14.store(&mut t2, 1, t3, At(0, 42721, 42747))?; } image.shape13.store(&mut s3, 0, t2, At(0, 42721, 42747))?; }
{ let mut t4 = image.shape13.field(s3.borrow(), 0, At(0, 42749, 42778))?.to_owned(); { let mut t5 = image.shape14.field(t4.borrow(), 1, At(0, 42749, 42778))?.to_owned(); { let key = (1_i64); let value = V::int(rt.add(s0, (5_i64), At(0, 42772, 42777))?); rt.list_store(&mut t5, key, value, At(0, 42749, 42778))?; } image.shape14.store(&mut t4, 1, t5, At(0, 42749, 42778))?; } image.shape13.store(&mut s3, 0, t4, At(0, 42749, 42778))?; }
{ let mut t6 = image.shape13.field(s3.borrow(), 0, At(0, 42780, 42809))?.to_owned(); { let mut t7 = image.shape14.field(t6.borrow(), 2, At(0, 42780, 42809))?.to_owned(); { let key = s1; let value = V::int(s0); rt.text_map_store(&mut t7, key, value); } image.shape14.store(&mut t6, 2, t7, At(0, 42780, 42809))?; } image.shape13.store(&mut s3, 0, t6, At(0, 42780, 42809))?; }
{ let mut t8 = image.shape13.field(s3.borrow(), 2, At(0, 42811, 42839))?.to_owned(); { let key = s1; let value = V::int(rt.add(s0, (2_i64), At(0, 42833, 42838))?); rt.text_map_store(&mut t8, key, value); } image.shape13.store(&mut s3, 2, t8, At(0, 42811, 42839))?; }
{ let value = { let value = image.constants[136].clone(); V::concat(&[image.shape13.field(s3.borrow(), 1, At(0, 42841, 42860))?.text(), value.text()]) }; image.shape13.store(&mut s3, 1, value, At(0, 42841, 42860))?; }
let mut s5 = image.constants[137].clone();
{ let outer = (s0 & (1_i64)); let inner = (1_i64); let value = V::int(s0); let mut row = rt.list_at(s5.borrow(), outer, At(0, 42906, 42934))?.to_owned(); rt.int_map_store(&mut row, inner, value); rt.list_store(&mut s5, outer, row, At(0, 42906, 42934))?; }
{ let outer = (0_i64); let inner = (2_i64); let value = V::int(rt.add(s0, (1_i64), At(0, 42950, 42955))?); let mut row = rt.list_at(s5.borrow(), outer, At(0, 42936, 42956))?.to_owned(); rt.int_map_store(&mut row, inner, value); rt.list_store(&mut s5, outer, row, At(0, 42936, 42956))?; }
return Ok({ let mut items = Vec::with_capacity(13); let item = V::int(image.shape14.field(image.shape13.field(s4.borrow(), 0, At(0, 42959, 42970))?, 0, At(0, 42959, 42976))?.int()); items.push(item); let item = V::int(image.shape14.field(image.shape13.field(s4.borrow(), 0, At(0, 42978, 42989))?, 1, At(0, 42978, 42995))?.list_int_count()); items.push(item); let item = V::int(image.shape14.field(image.shape13.field(s4.borrow(), 0, At(0, 43003, 43014))?, 2, At(0, 43003, 43021))?.count()); items.push(item); let item = V::int(image.shape13.field(s4.borrow(), 2, At(0, 43029, 43042))?.count()); items.push(item); let item = V::int(image.shape14.field(image.shape13.field(s3.borrow(), 0, At(0, 43050, 43061))?, 0, At(0, 43050, 43067))?.int()); items.push(item); let item = V::int(image.shape14.field(image.shape13.field(s3.borrow(), 0, At(0, 43069, 43080))?, 1, At(0, 43069, 43086))?.list_int_count()); items.push(item); let item = V::int(rt.list_int_at(image.shape14.field(image.shape13.field(s3.borrow(), 0, At(0, 43094, 43105))?, 1, At(0, 43094, 43111))?, (0_i64), At(0, 43094, 43114))?); items.push(item); let item = V::int(rt.list_int_at(image.shape14.field(image.shape13.field(s3.borrow(), 0, At(0, 43116, 43127))?, 1, At(0, 43116, 43133))?, (1_i64), At(0, 43116, 43136))?); items.push(item); let item = V::int(rt.text_at(image.shape14.field(image.shape13.field(s3.borrow(), 0, At(0, 43138, 43149))?, 2, At(0, 43138, 43156))?, s1, At(0, 43138, 43162))?.int()); items.push(item); let item = V::int(rt.text_at(image.shape13.field(s3.borrow(), 2, At(0, 43164, 43177))?, s1, At(0, 43164, 43183))?.int()); items.push(item); let item = V::int((image.shape13.field(s3.borrow(), 1, At(0, 43185, 43196))?.text().len() as i64)); items.push(item); let item = match rt.list_at(s5.borrow(), (0_i64), At(0, 43209, 43217))?.int_entry((2_i64)) { Some(value) => value.to_owned(), None => V::int(rt.sub((0_i64), (1_i64), At(0, 43228, 43230))?) }; items.push(item); let item = match rt.list_at(s5.borrow(), (1_i64), At(0, 43232, 43240))?.int_entry((1_i64)) { Some(value) => value.to_owned(), None => match rt.list_at(s5.borrow(), (0_i64), At(0, 43251, 43259))?.int_entry((1_i64)) { Some(value) => value.to_owned(), None => V::int(rt.sub((0_i64), (2_i64), At(0, 43270, 43272))?) } }; items.push(item); V::list(items) });
}

fn xsh_147_unit_check(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<(), Exit> {
let _profile_frame = rt.profile_frame(147);
if (s0 == (2_i64)) { return Ok::<(), Exit>(());
 }
{ let list = rt.split(s1, ","); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 43452, 43543))?; position += 1; let mut s3 = value; if (s3.text() == "a") { return Err::<(), Exit>(raise("Case", "Case", "Failed", vec![("message", V::str(s1)), ("code", V::int(s0))]));
 }
 } }
return Ok::<(), Exit>(());
}

fn xsh_148_case_unit_returns(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<(), Exit> {
let _profile_frame = rt.profile_frame(148);
match { let a0 = s0; let a1 = s1; rt.enter_call(147); let result = xsh_147_unit_check(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 147, At(0, 43624, 43643))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 43624, 43644))) };
let _ = { let result = { let a0 = rt.sub(s0, (2_i64), At(0, 43665, 43670))?; let a1 = "a"; rt.enter_call(147); let result = xsh_147_unit_check(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 147, At(0, 43654, 43676))) }; rt.settle(result.map(|()| V::unit()))? };
if (s0 == (1_i64)) { return Ok::<(), Exit>(());
 }
match { let a0 = rt.add(s0, (1_i64), At(0, 43718, 43723))?; let a1 = s1; rt.enter_call(147); let result = xsh_147_unit_check(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 147, At(0, 43707, 43730))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 43707, 43731))) };
return Ok(());
}

fn xsh_149_size_result(rt: &mut Runtime<'_>, image: &Image, s0: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(149);
return { let subject = V::str(s0); match subject.borrow().text() { "Empty" => { Ok::<V, Exit>(image.constants[138].clone()) }, "Short" => { Ok::<V, Exit>(image.constants[139].clone()) }, _ => { Err::<V, Exit>(raise("Case", "Case", "Failed", vec![("message", V::str(s0)), ("code", V::int(rt.sub((0_i64), (1_i64), At(0, 43996, 43998))?))])) } } };
}

fn xsh_150_case_str_match_result(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(150);
let mut s3 = match { let a0 = (if ((s0 == (7_i64)) || (s1 == "ab")) { "Short" } else { "Empty" }); rt.enter_call(149); let result = xsh_149_size_result(rt, image, a0); result.map_err(|exit| rt.left(exit, 149, At(0, 44091, 44158))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 44091, 44159))) };
let mut s4 = match { let a0 = s1; rt.enter_call(149); let result = xsh_149_size_result(rt, image, a0); result.map_err(|exit| rt.left(exit, 149, At(0, 44177, 44194))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; image.constants[140].clone() } };
return Ok::<V, Exit>(V::list(vec![{ let a0 = s3.borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result }?, { let a0 = s4.borrow(); rt.enter_call(27); let result = xsh_27_size_name(rt, image, a0); result }?]));
}

fn xsh_151_case_bytes_predicates(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(151);
let mut s3 = image.constants[141].clone();
let mut s4 = V::bytes(s1.as_bytes());
let mut s5 = { let mut items = Vec::with_capacity(6); let item = (if { let a0 = s3.borrow(); let a1 = image.constants[142].borrow(); rt.bytes_starts_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0 = s3.borrow(); let a1 = image.constants[143].borrow(); rt.bytes_starts_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0 = s3.borrow(); let a1 = image.constants[144].borrow(); rt.bytes_ends_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0 = s3.borrow(); let a1 = image.constants[60].borrow(); rt.bytes_ends_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0 = s4.borrow(); let a1 = image.constants[145].borrow(); rt.bytes_starts_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); let item = (if { let a0 = s4.borrow(); let a1 = image.constants[146].borrow(); rt.bytes_ends_with(a0, a1) } { { V::int((1_i64)) } } else { { V::int((0_i64)) } }); items.push(item); V::list(items) };
if { let a0 = s3.borrow(); let a1 = image.constants[143].borrow(); rt.bytes_starts_with(a0, a1) } { { let item = V::int((7_i64)); rt.list_push(&mut s5, item); }
 }
if { let a0 = s3.borrow(); let a1 = image.constants[147].borrow(); rt.bytes_ends_with(a0, a1) } { { let item = V::int((8_i64)); rt.list_push(&mut s5, item); }
 }
if { let a0 = s4.borrow(); let a1 = image.constants[145].borrow(); rt.bytes_starts_with(a0, a1) } { { let item = V::int((9_i64)); rt.list_push(&mut s5, item); }
 }
if { let a0 = s4.borrow(); let a1 = image.constants[146].borrow(); rt.bytes_ends_with(a0, a1) } { { let item = V::int((10_i64)); rt.list_push(&mut s5, item); }
 }
{ let item = V::int(rt.add(s3.borrow().bytes_count(), s0, At(0, 44932, 44946))?); rt.list_push(&mut s5, item); }
return Ok(s5);
}

fn xsh_152_case_field_list_store(rt: &mut Runtime<'_>, image: &Image, call_site: CallSite, s0: i64, s1: &str) -> Result<i64, Exit> {
let _profile_frame = rt.profile_frame(152);
let mut s3 = (if (s0 < (0_i64)) { { (0_i64) } } else if (s0 > (40_i64)) { { (40_i64) } } else { { s0 } });
let mut s4 = rt.rem(s3, (5_i64), At(0, 45278, 45287))?;
let mut s5 = V::concat(&[s1, "!"]);
let mut s6 = V::empty_list();
let mut s7 = V::empty_list();
let mut s8 = V::empty_list();
let mut s9 = (0_i64);
while (s9 < s3) { rt.poll_while(call_site, At(0, 45380, 45481))?; { let item = V::int(rt.add(s9, s4, At(0, 45412, 45420))?); rt.list_push(&mut s6, item); }
{ let item = V::bool((rt.rem(s9, (2_i64), At(0, 45436, 45441))? == (0_i64))); rt.list_push(&mut s7, item); }
{ let item = V::str(s1); rt.list_push(&mut s8, item); }
s9 = { let value = (1_i64); rt.add(s9, value, At(0, 45471, 45478))? };
 }
let mut s10 = { let f0 = s6.clone(); let f1 = s7.clone(); let f2 = s8.clone(); image.shape15.record([f0, f1, f2]) };
let mut s11 = (0_i64);
while (s11 < (3_i64)) { rt.poll_while(call_site, At(0, 45547, 45736))?; let mut s12 = (0_i64);
while (s12 < s3) { rt.poll_while(call_site, At(0, 45582, 45718))?; { let key = s12; let value = V::int(rt.add(s12, s11, At(0, 45623, 45631))?); image.shape15.field_list_store(&mut s10, 0, key, value, At(0, 45606, 45632))?; }
{ let key = s12; let value = V::bool((rt.rem(s11, (2_i64), At(0, 45655, 45663))? == (0_i64))); image.shape15.field_list_store(&mut s10, 1, key, value, At(0, 45638, 45669))?; }
{ let key = s12; let value = s5.clone(); image.shape15.field_list_store(&mut s10, 2, key, value, At(0, 45675, 45700))?; }
s12 = { let value = (1_i64); rt.add(s12, value, At(0, 45706, 45713))? };
 }
s11 = { let value = (1_i64); rt.add(s11, value, At(0, 45723, 45733))? };
 }
let mut s13 = s10.clone();
if (s3 > (0_i64)) { { let key = (0_i64); let value = V::int((77_i64)); image.shape15.field_list_store(&mut s10, 0, key, value, At(0, 45779, 45799))?; }
{ let key = (0_i64); let value = (if rt.list_at(image.shape15.field(s13.borrow(), 1, At(0, 45821, 45833))?, (0_i64), At(0, 45821, 45836))?.bool() { V::bool(false) } else { V::bool(true) }); image.shape15.field_list_store(&mut s10, 1, key, value, At(0, 45803, 45837))?; }
{ let key = (0_i64); let value = image.constants[148].clone(); image.shape15.field_list_store(&mut s10, 2, key, value, At(0, 45841, 45867))?; }
 }
let mut s14 = (0_i64);
let mut s15 = (0_i64);
while (s15 < s3) { rt.poll_while(call_site, At(0, 45901, 46196))?; s14 = { let value = rt.list_int_at(image.shape15.field(s10.borrow(), 0, At(0, 45932, 45943))?, s15, At(0, 45932, 45946))?; rt.add(s14, value, At(0, 45923, 45947))? };
if rt.list_at(image.shape15.field(s10.borrow(), 1, At(0, 45954, 45965))?, s15, At(0, 45954, 45968))?.bool() { s14 = { let value = (3_i64); rt.add(s14, value, At(0, 45971, 45981))? };
 }
s14 = { let value = (rt.list_at(image.shape15.field(s10.borrow(), 2, At(0, 45997, 46007))?, s15, At(0, 45997, 46010))?.text().len() as i64); rt.add(s14, value, At(0, 45988, 46022))? };
if (rt.list_int_at(image.shape15.field(s13.borrow(), 0, At(0, 46029, 46041))?, s15, At(0, 46029, 46044))? == (77_i64)) { s14 = { let value = (1000_i64); rt.add(s14, value, At(0, 46053, 46066))? };
 }
if (rt.list_at(image.shape15.field(s13.borrow(), 1, At(0, 46076, 46088))?, s15, At(0, 46076, 46091))?.bool() != rt.list_at(image.shape15.field(s10.borrow(), 1, At(0, 46095, 46106))?, s15, At(0, 46095, 46109))?.bool()) { s14 = { let value = (100_i64); rt.add(s14, value, At(0, 46112, 46124))? };
 }
if (rt.list_at(image.shape15.field(s13.borrow(), 2, At(0, 46134, 46145))?, s15, At(0, 46134, 46148))?.text() != rt.list_at(image.shape15.field(s10.borrow(), 2, At(0, 46152, 46162))?, s15, At(0, 46152, 46165))?.text()) { s14 = { let value = (10_i64); rt.add(s14, value, At(0, 46168, 46179))? };
 }
s15 = { let value = (1_i64); rt.add(s15, value, At(0, 46186, 46193))? };
 }
return Ok::<i64, Exit>(s14);
}

fn xsh_153_case_bytes_patch_handover(rt: &mut Runtime<'_>, image: &Image, call_site: CallSite, s0: i64, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(153);
let mut s3 = (if (s0 < (0_i64)) { { (0_i64) } } else if (s0 > (60_i64)) { { (60_i64) } } else { { s0 } });
let mut s4 = V::bytes(s1.as_bytes());
let mut s5 = s4.clone();
let mut s6 = image.constants[67].clone();
let mut s7 = (0_i64);
while (s7 < s3) { rt.poll_while(call_site, At(0, 46553, 46638))?; { let offset = rt.rem(s7, (7_i64), At(0, 46603, 46608))?; let patch = s6.borrow(); match rt.bytes_with_handover(&mut s5, offset, patch, At(0, 46581, 46616)) { Some(value) => s5 = value, None => () } };
s7 = { let value = (1_i64); rt.add(s7, value, At(0, 46628, 46635))? };
 }
let mut s10 = match rt.bytes_with(s5.borrow(), (100000_i64), s6.borrow(), At(0, 46654, 46690)) { None => s5.clone(), Some(value) => { let s9 = value; s9.clone() } };
let mut s11 = s5.clone();
{ let offset = (0_i64); let patch = image.constants[149].borrow(); match rt.bytes_with_handover(&mut s5, offset, patch, At(0, 46724, 46754)) { Some(value) => s5 = value, None => () } };
let mut s13 = rt.slice_value(s4.borrow(), Option::<i64>::None, Some((2_i64)), At(0, 46775, 46784))?;
{ let offset = (1_i64); let patch = image.constants[150].borrow(); match rt.bytes_with_handover(&mut s13, offset, patch, At(0, 46794, 46825)) { Some(value) => s13 = value, None => () } };
s5 = match rt.bytes_with(s5.borrow(), (1_i64), (rt.slice_value(s5.borrow(), Option::<i64>::None, Some((1_i64)), At(0, 46867, 46875))?).borrow(), At(0, 46842, 46876)) { None => s5.clone(), Some(value) => { let s15 = value; s15.clone() } };
let mut s17 = match rt.bytes_with(s4.borrow(), (100000_i64), s6.borrow(), At(0, 46898, 46935)) { None => image.constants[38].clone(), Some(value) => { let s16 = value; s16.clone() } };
return Ok::<V, Exit>(V::concat(&[({ let a0 = s4.borrow(); rt.bytes_hex(a0) }).borrow().text(), "|", ({ let a0 = s5.borrow(); rt.bytes_hex(a0) }).borrow().text(), "|", ({ let a0 = s10.borrow(); rt.bytes_hex(a0) }).borrow().text(), "|", ({ let a0 = s11.borrow(); rt.bytes_hex(a0) }).borrow().text(), "|", ({ let a0 = s13.borrow(); rt.bytes_hex(a0) }).borrow().text(), "|", ({ let a0 = s17.borrow(); rt.bytes_hex(a0) }).borrow().text()]));
}

pub const NATIVE: &[Native<Image>] = &[
    Native { index: 0, name: "case_copies", depth: 1, fallible: true, run: |rt, image, args| { let call_site = rt.entry_call_site(); xsh_0_case_copies(rt, image, call_site, args.at(0).int(), args.at(1).text()) }, boundaries: &[] },
    Native { index: 1, name: "checked", depth: 1, fallible: true, run: |rt, image, args| xsh_1_checked(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 2, name: "case_kept_result", depth: 2, fallible: true, run: |rt, image, args| xsh_2_case_kept_result(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 3, name: "case_result_items", depth: 2, fallible: true, run: |rt, image, args| xsh_3_case_result_items(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 4, name: "case_result_choice", depth: 2, fallible: true, run: |rt, image, args| xsh_4_case_result_choice(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 5, name: "case_result_record", depth: 2, fallible: false, run: |rt, image, args| xsh_5_case_result_record(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 6, name: "case_unsigned_let", depth: 1, fallible: false, run: |rt, image, args| xsh_6_case_unsigned_let(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 7, name: "case_unsigned_assign", depth: 1, fallible: false, run: |rt, image, args| xsh_7_case_unsigned_assign(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 8, name: "case_parts", depth: 1, fallible: false, run: |rt, image, args| xsh_8_case_parts(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 9, name: "case_call_order", depth: 2, fallible: true, run: |rt, image, args| xsh_9_case_call_order(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 10, name: "case_written_list", depth: 1, fallible: false, run: |rt, image, args| xsh_10_case_written_list(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 11, name: "case_kept_items", depth: 1, fallible: false, run: |rt, image, args| xsh_11_case_kept_items(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 12, name: "case_guard", depth: 1, fallible: false, run: |rt, image, args| xsh_12_case_guard(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 13, name: "case_find", depth: 1, fallible: false, run: |rt, image, args| xsh_13_case_find(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 14, name: "case_edges", depth: 1, fallible: false, run: |rt, image, args| xsh_14_case_edges(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 15, name: "propagated", depth: 2, fallible: true, run: |rt, image, args| xsh_15_propagated(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 16, name: "returned", depth: 3, fallible: true, run: |rt, image, args| xsh_16_returned(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 17, name: "held", depth: 3, fallible: true, run: |rt, image, args| xsh_17_held(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 18, name: "stated", depth: 4, fallible: true, run: |rt, image, args| xsh_18_stated(rt, image, args.at(0).int()).map(|()| V::unit()), boundaries: &[] },
    Native { index: 19, name: "case_path_returned", depth: 4, fallible: true, run: |rt, image, args| xsh_19_case_path_returned(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 20, name: "case_path_kept", depth: 4, fallible: true, run: |rt, image, args| xsh_20_case_path_kept(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 21, name: "case_path_stated", depth: 5, fallible: true, run: |rt, image, args| xsh_21_case_path_stated(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 22, name: "case_path_handled", depth: 4, fallible: true, run: |rt, image, args| xsh_22_case_path_handled(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 23, name: "case_path_unpropagated", depth: 4, fallible: true, run: |rt, image, args| xsh_23_case_path_unpropagated(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 24, name: "case_spin", depth: 1, fallible: false, run: |rt, image, args| { let call_site = rt.entry_call_site(); xsh_24_case_spin(rt, image, call_site, args.at(0).int(), args.at(1).text()).map(V::int) }, boundaries: &[] },
    Native { index: 25, name: "size_of", depth: 1, fallible: false, run: |rt, image, args| xsh_25_size_of(rt, image, args.at(0).text(), args.or(1, &image.constants[4]).int(), args.or(2, &image.constants[5])), boundaries: &[] },
    Native { index: 26, name: "moved", depth: 1, fallible: false, run: |rt, image, args| xsh_26_moved(rt, image, args.at(0).to_owned(), args.at(1).int(), args.or(2, &image.constants[6]).text()), boundaries: &[] },
    Native { index: 27, name: "size_name", depth: 1, fallible: false, run: |rt, image, args| xsh_27_size_name(rt, image, args.at(0)), boundaries: &[] },
    Native { index: 28, name: "case_variants", depth: 2, fallible: false, run: |rt, image, args| xsh_28_case_variants(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 29, name: "case_record_stores", depth: 2, fallible: false, run: |rt, image, args| xsh_29_case_record_stores(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 30, name: "wound", depth: 1, fallible: false, run: |rt, image, args| xsh_30_wound(rt, image, args.at(0).to_owned(), args.at(1).int()), boundaries: &[] },
    Native { index: 31, name: "case_record_handed", depth: 2, fallible: false, run: |rt, image, args| xsh_31_case_record_handed(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 32, name: "case_bytes", depth: 1, fallible: false, run: |rt, image, args| xsh_32_case_bytes(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 33, name: "case_byte_overflow", depth: 1, fallible: false, run: |rt, image, args| xsh_33_case_byte_overflow(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 34, name: "case_division", depth: 1, fallible: false, run: |rt, image, args| xsh_34_case_division(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 35, name: "case_regex", depth: 1, fallible: false, run: |rt, image, args| xsh_35_case_regex(rt, image, args.at(0).int(), args.at(1).text()).map(V::bool), boundaries: &[] },
    Native { index: 36, name: "case_numbers", depth: 1, fallible: false, run: |rt, image, args| xsh_36_case_numbers(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 37, name: "lookup", depth: 1, fallible: false, run: |rt, image, args| xsh_37_lookup(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 38, name: "case_optional_binding", depth: 2, fallible: false, run: |rt, image, args| xsh_38_case_optional_binding(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 39, name: "case_from_end", depth: 1, fallible: false, run: |rt, image, args| xsh_39_case_from_end(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 40, name: "case_decode", depth: 1, fallible: false, run: |rt, image, args| xsh_40_case_decode(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 41, name: "case_decode_error", depth: 1, fallible: true, run: |rt, image, args| xsh_41_case_decode_error(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 42, name: "case_ranges", depth: 1, fallible: false, run: |rt, image, args| xsh_42_case_ranges(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 43, name: "case_range_ends", depth: 1, fallible: false, run: |rt, image, args| xsh_43_case_range_ends(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 44, name: "case_map_index", depth: 1, fallible: false, run: |rt, image, args| xsh_44_case_map_index(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 45, name: "case_join", depth: 1, fallible: false, run: |rt, image, args| xsh_45_case_join(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 46, name: "case_constant_records", depth: 1, fallible: false, run: |rt, image, args| xsh_46_case_constant_records(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 49, name: "case_record_field_order", depth: 1, fallible: false, run: |rt, image, args| xsh_49_case_record_field_order(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 50, name: "record_list_item", depth: 1, fallible: true, run: |rt, image, args| xsh_50_record_list_item(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 51, name: "case_record_direct_list", depth: 2, fallible: true, run: |rt, image, args| xsh_51_case_record_direct_list(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 52, name: "record_mixed_item", depth: 1, fallible: true, run: |rt, image, args| xsh_52_record_mixed_item(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 53, name: "case_record_mixed_consumer", depth: 2, fallible: true, run: |rt, image, args| xsh_53_case_record_mixed_consumer(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 54, name: "record_narrow", depth: 1, fallible: false, run: |rt, image, args| xsh_54_record_narrow(rt, image, args.at(0)), boundaries: &[] },
    Native { index: 55, name: "case_record_width", depth: 2, fallible: false, run: |rt, image, args| xsh_55_case_record_width(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 56, name: "long_list_item", depth: 1, fallible: true, run: |rt, image, args| xsh_56_long_list_item(rt, image, args.at(0).int(), args.at(1).int(), args.at(2).text()), boundaries: &[] },
    Native { index: 57, name: "case_long_list", depth: 2, fallible: true, run: |rt, image, args| xsh_57_case_long_list(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 58, name: "case_long_nested", depth: 1, fallible: false, run: |rt, image, args| xsh_58_case_long_nested(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 59, name: "case_long_record_snapshots", depth: 2, fallible: false, run: |rt, image, args| xsh_59_case_long_record_snapshots(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 60, name: "case_list_shapes", depth: 1, fallible: false, run: |rt, image, args| xsh_60_case_list_shapes(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 61, name: "long_word", depth: 1, fallible: false, run: |rt, image, args| xsh_61_long_word(rt, image, args.or(0, &image.constants[31]).int(), args.or(1, &image.constants[32]).text()), boundaries: &[] },
    Native { index: 62, name: "case_long_checks_defaults", depth: 2, fallible: true, run: |rt, image, args| xsh_62_case_long_checks_defaults(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 63, name: "case_word_ops", depth: 1, fallible: false, run: |rt, image, args| xsh_63_case_word_ops(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 64, name: "case_word_shift_count", depth: 1, fallible: false, run: |rt, image, args| xsh_64_case_word_shift_count(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 65, name: "case_bytes_reads", depth: 1, fallible: false, run: |rt, image, args| xsh_65_case_bytes_reads(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 66, name: "case_bytes_sum", depth: 1, fallible: false, run: |rt, image, args| xsh_66_case_bytes_sum(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 67, name: "case_bytes_slice", depth: 1, fallible: false, run: |rt, image, args| xsh_67_case_bytes_slice(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 68, name: "case_bytes_pack", depth: 1, fallible: true, run: |rt, image, args| xsh_68_case_bytes_pack(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 69, name: "case_bytes_pack_errors", depth: 1, fallible: false, run: |rt, image, args| xsh_69_case_bytes_pack_errors(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 70, name: "error_make", depth: 1, fallible: false, run: |rt, image, args| xsh_70_error_make(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 71, name: "case_error_raised", depth: 2, fallible: true, run: |rt, image, args| xsh_71_case_error_raised(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 72, name: "case_error_branch", depth: 1, fallible: true, run: |rt, image, args| xsh_72_case_error_branch(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 73, name: "case_error_fallback", depth: 3, fallible: false, run: |rt, image, args| xsh_73_case_error_fallback(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 74, name: "case_discard_comp", depth: 1, fallible: false, run: |rt, image, args| xsh_74_case_discard_comp(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 75, name: "case_bytes_module", depth: 1, fallible: true, run: |rt, image, args| xsh_75_case_bytes_module(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 76, name: "case_bytes_module_errors", depth: 1, fallible: false, run: |rt, image, args| xsh_76_case_bytes_module_errors(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 77, name: "frame_size_sum", depth: 1, fallible: false, run: |rt, image, args| xsh_77_frame_size_sum(rt, image, args.at(0)).map(V::int), boundaries: &[] },
    Native { index: 78, name: "frame_rank", depth: 1, fallible: false, run: |rt, image, args| xsh_78_frame_rank(rt, image, args.at(0)).map(V::int), boundaries: &[] },
    Native { index: 79, name: "case_variant_patterns", depth: 2, fallible: false, run: |rt, image, args| xsh_79_case_variant_patterns(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 80, name: "case_variant_fields", depth: 1, fallible: false, run: |rt, image, args| xsh_80_case_variant_fields(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 81, name: "variant_helper", depth: 1, fallible: false, run: |rt, image, args| xsh_81_variant_helper(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 82, name: "case_variant_call", depth: 2, fallible: false, run: |rt, image, args| xsh_82_case_variant_call(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 83, name: "case_record_spread", depth: 1, fallible: false, run: |rt, image, args| xsh_83_case_record_spread(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 84, name: "case_const_spread", depth: 1, fallible: false, run: |rt, image, args| xsh_84_case_const_spread(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 85, name: "pick_index", depth: 1, fallible: false, run: |rt, image, args| xsh_85_pick_index(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 86, name: "pick_key", depth: 1, fallible: false, run: |rt, image, args| xsh_86_pick_key(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 87, name: "pick_bytes", depth: 1, fallible: false, run: |rt, image, args| xsh_87_pick_bytes(rt, image, args.at(0).int()), boundaries: &[] },
    Native { index: 88, name: "case_method_call_args", depth: 2, fallible: true, run: |rt, image, args| xsh_88_case_method_call_args(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 89, name: "case_list_slice", depth: 1, fallible: false, run: |rt, image, args| xsh_89_case_list_slice(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 90, name: "case_bytes_loop_slice", depth: 1, fallible: false, run: |rt, image, args| xsh_90_case_bytes_loop_slice(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 91, name: "case_str_map", depth: 1, fallible: false, run: |rt, image, args| xsh_91_case_str_map(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 92, name: "case_compound_stores", depth: 1, fallible: false, run: |rt, image, args| xsh_92_case_compound_stores(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 93, name: "case_str_methods", depth: 1, fallible: true, run: |rt, image, args| xsh_93_case_str_methods(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 94, name: "pick_rel", depth: 1, fallible: false, run: |rt, image, args| xsh_94_pick_rel(rt, image, args.at(0), args.at(1).int()), boundaries: &[] },
    Native { index: 95, name: "case_utf8_nullmatch", depth: 2, fallible: true, run: |rt, image, args| xsh_95_case_utf8_nullmatch(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 96, name: "case_pipelines", depth: 1, fallible: false, run: |rt, image, args| xsh_96_case_pipelines(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 97, name: "problem_of", depth: 1, fallible: true, run: |rt, image, args| xsh_97_problem_of(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 98, name: "problem_size", depth: 1, fallible: false, run: |rt, image, args| xsh_98_problem_size(rt, image, args.at(0)).map(V::int), boundaries: &[] },
    Native { index: 99, name: "problem_result_size", depth: 1, fallible: false, run: |rt, image, args| xsh_99_problem_result_size(rt, image, args.at(0)).map(V::int), boundaries: &[] },
    Native { index: 100, name: "problem_text", depth: 1, fallible: false, run: |rt, image, args| xsh_100_problem_text(rt, image, args.at(0), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 101, name: "case_error_patterns", depth: 2, fallible: false, run: |rt, image, args| xsh_101_case_error_patterns(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 102, name: "case_path_stores", depth: 1, fallible: false, run: |rt, image, args| xsh_102_case_path_stores(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 103, name: "tag_name", depth: 1, fallible: false, run: |rt, image, args| xsh_103_tag_name(rt, image, args.at(0).text()), boundaries: &[] },
    Native { index: 104, name: "code_of", depth: 1, fallible: false, run: |rt, image, args| xsh_104_code_of(rt, image, args.at(0).text(), args.at(1).int()).map(V::int), boundaries: &[] },
    Native { index: 105, name: "case_str_match", depth: 2, fallible: false, run: |rt, image, args| xsh_105_case_str_match(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 106, name: "find_limit", depth: 1, fallible: false, run: |rt, image, args| xsh_106_find_limit(rt, image, args.at(0).int(), args.at(1).int()).map(V::int), boundaries: &[] },
    Native { index: 107, name: "count_bytes", depth: 1, fallible: false, run: |rt, image, args| xsh_107_count_bytes(rt, image, args.at(0).text()).map(V::int), boundaries: &[] },
    Native { index: 108, name: "early", depth: 1, fallible: true, run: |rt, image, args| xsh_108_early(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 109, name: "case_loops", depth: 2, fallible: false, run: |rt, image, args| xsh_109_case_loops(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 110, name: "case_list_concat", depth: 1, fallible: false, run: |rt, image, args| xsh_110_case_list_concat(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 111, name: "case_const_tags", depth: 2, fallible: false, run: |rt, image, args| xsh_111_case_const_tags(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 112, name: "byte_shift", depth: 1, fallible: false, run: |rt, image, args| xsh_112_byte_shift(rt, image, args.at(0).int(), args.at(1).int()).map(V::int), boundaries: &[] },
    Native { index: 113, name: "byte_width", depth: 1, fallible: false, run: |rt, image, args| xsh_113_byte_width(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 114, name: "case_bytes_computed", depth: 2, fallible: true, run: |rt, image, args| xsh_114_case_bytes_computed(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 115, name: "case_result_patterns", depth: 1, fallible: true, run: |rt, image, args| xsh_115_case_result_patterns(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 116, name: "case_result_propagate", depth: 1, fallible: true, run: |rt, image, args| xsh_116_case_result_propagate(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 117, name: "case_result_statements", depth: 1, fallible: false, run: |rt, image, args| xsh_117_case_result_statements(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 118, name: "case_for_enumerate", depth: 1, fallible: false, run: |rt, image, args| xsh_118_case_for_enumerate(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 119, name: "case_for_enumerate_break", depth: 1, fallible: false, run: |rt, image, args| xsh_119_case_for_enumerate_break(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 120, name: "case_for_map", depth: 1, fallible: false, run: |rt, image, args| xsh_120_case_for_map(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 121, name: "case_method_results", depth: 1, fallible: true, run: |rt, image, args| xsh_121_case_method_results(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 123, name: "case_hybrid_recursive", depth: 1, fallible: false, run: |rt, image, args| xsh_123_case_hybrid_recursive(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_123 },
    Native { index: 125, name: "case_hybrid_construct", depth: 1, fallible: false, run: |rt, image, args| xsh_125_case_hybrid_construct(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_125 },
    Native { index: 126, name: "hybrid_forward", depth: 1, fallible: false, run: |rt, image, args| xsh_126_hybrid_forward(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_126 },
    Native { index: 127, name: "case_hybrid_transitive", depth: 2, fallible: false, run: |rt, image, args| xsh_127_case_hybrid_transitive(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 129, name: "case_hybrid_result", depth: 1, fallible: true, run: |rt, image, args| xsh_129_case_hybrid_result(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_129 },
    Native { index: 130, name: "case_hybrid_propagate", depth: 1, fallible: true, run: |rt, image, args| xsh_130_case_hybrid_propagate(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_130 },
    Native { index: 132, name: "case_hybrid_nested", depth: 1, fallible: true, run: |rt, image, args| xsh_132_case_hybrid_nested(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_132 },
    Native { index: 134, name: "case_hybrid_handled", depth: 1, fallible: true, run: |rt, image, args| xsh_134_case_hybrid_handled(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_134 },
    Native { index: 137, name: "case_hybrid_defer", depth: 1, fallible: true, run: |rt, image, args| xsh_137_case_hybrid_defer(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: BOUNDARIES_137 },
    Native { index: 138, name: "case_let_discard", depth: 2, fallible: true, run: |rt, image, args| xsh_138_case_let_discard(rt, image, args.at(0).int(), args.at(1).text()).map(V::int), boundaries: &[] },
    Native { index: 139, name: "default_total", depth: 2, fallible: false, run: |rt, image, args| xsh_139_default_total(rt, image, args.or(0, &image.constants[119]), args.or(1, &image.constants[49]), args.or(2, &image.constants[120]), args.or(3, &image.constants[121]), args.or(4, &image.constants[122]), args.or(5, &image.constants[123]).int()).map(V::int), boundaries: &[] },
    Native { index: 140, name: "case_defaults", depth: 3, fallible: false, run: |rt, image, args| xsh_140_case_defaults(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 141, name: "case_str_map_index", depth: 1, fallible: false, run: |rt, image, args| xsh_141_case_str_map_index(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 142, name: "case_partial_targets", depth: 1, fallible: false, run: |rt, image, args| xsh_142_case_partial_targets(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 143, name: "call_name", depth: 1, fallible: false, run: |rt, image, args| xsh_143_call_name(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 144, name: "call_num", depth: 1, fallible: false, run: |rt, image, args| xsh_144_call_num(rt, image, args.at(0).int()).map(V::int), boundaries: &[] },
    Native { index: 145, name: "case_membership_calls", depth: 2, fallible: false, run: |rt, image, args| xsh_145_case_membership_calls(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 146, name: "case_nested_stores", depth: 1, fallible: false, run: |rt, image, args| xsh_146_case_nested_stores(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 147, name: "unit_check", depth: 1, fallible: true, run: |rt, image, args| xsh_147_unit_check(rt, image, args.at(0).int(), args.at(1).text()).map(|()| V::unit()), boundaries: &[] },
    Native { index: 148, name: "case_unit_returns", depth: 2, fallible: true, run: |rt, image, args| xsh_148_case_unit_returns(rt, image, args.at(0).int(), args.at(1).text()).map(|()| V::unit()), boundaries: &[] },
    Native { index: 149, name: "size_result", depth: 1, fallible: true, run: |rt, image, args| xsh_149_size_result(rt, image, args.at(0).text()), boundaries: &[] },
    Native { index: 150, name: "case_str_match_result", depth: 2, fallible: true, run: |rt, image, args| xsh_150_case_str_match_result(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 151, name: "case_bytes_predicates", depth: 1, fallible: false, run: |rt, image, args| xsh_151_case_bytes_predicates(rt, image, args.at(0).int(), args.at(1).text()), boundaries: &[] },
    Native { index: 152, name: "case_field_list_store", depth: 1, fallible: true, run: |rt, image, args| { let call_site = rt.entry_call_site(); xsh_152_case_field_list_store(rt, image, call_site, args.at(0).int(), args.at(1).text()).map(V::int) }, boundaries: &[] },
    Native { index: 153, name: "case_bytes_patch_handover", depth: 1, fallible: true, run: |rt, image, args| { let call_site = rt.entry_call_site(); xsh_153_case_bytes_patch_handover(rt, image, call_site, args.at(0).int(), args.at(1).text()) }, boundaries: &[] },
];
