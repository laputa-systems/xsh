use xsh::native_lex::{
    At, Exit, Native, R, Requirement, Runtime, Shape, V, failure, find, present, raise, text_in, unwrap,
};

pub struct Image {
    shape0: Shape<5>,
    shape1: Shape<2>,
    constant0: V,
    constant1: V,
}

impl Image {
    pub fn new(rt: &Runtime<'_>) -> Result<Self, String> {
        Ok(Self {
            shape0: rt.shape(["after", "before", "counts", "kept", "total"]),
            shape1: rt.shape(["first", "second"]),
            constant0: V::str("low"),
            constant1: V::str("none"),
        })
    }
}

fn xsh_0_case_copies(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, "");
let mut s4 = V::empty_list();
let mut s5 = (0_i64);
while (s5 < s3.borrow().count()) { rt.poll(At(0, 431, 492))?; { let item = V::int(s5); rt.list_push(&mut s4, item); }
s5 = { let value = (1_i64); rt.add(s5, value, At(0, 479, 490))? };
 }
if (s0 == (1_i64)) { { let key = rt.add(s5, (1_i64), At(0, 513, 523))?; let value = V::int(rt.add((9223372036854775807_i64), s5, At(0, 527, 555))?); rt.list_store(&mut s4, key, value, At(0, 507, 555))?; }
 }
if (s0 == (2_i64)) { { let key = rt.add((9223372036854775807_i64), s5, At(0, 578, 606))?; let value = V::int(rt.list_at(s4.borrow(), rt.add(s5, (1_i64), At(0, 616, 626))?, At(0, 610, 627))?.int()); rt.list_store(&mut s4, key, value, At(0, 572, 627))?; }
 }
if (s0 == (3_i64)) { s5 = rt.sub(rt.list_at(s4.borrow(), rt.add(s5, (1_i64), At(0, 659, 669))?, At(0, 653, 670))?.int(), rt.list_at(s4.borrow(), rt.add(s5, (2_i64), At(0, 679, 689))?, At(0, 673, 690))?.int(), At(0, 653, 690))?;
 }
let mut s6 = s4.clone();
{ let key = (0_i64); let value = V::int((100_i64)); rt.list_store(&mut s4, key, value, At(0, 716, 731))?; }
{ let item = V::int((200_i64)); rt.list_push(&mut s4, item); }
let mut s7 = V::empty_map();
{ let key = (1_i64); let value = V::int((1_i64)); rt.int_map_store(&mut s7, key, value); }
let mut s8 = s7.clone();
{ let key = (1_i64); let value = V::int((2_i64)); rt.int_map_store(&mut s7, key, value); }
{ let key = (2_i64); let value = V::int((3_i64)); rt.int_map_store(&mut s7, key, value); }
let mut s9 = (0_i64);
{ let list = s4.clone(); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 867, 919))?; position += 1; let mut s10 = value.int(); { let key = (1_i64); let value = V::int(s10); rt.list_store(&mut s4, key, value, At(0, 887, 903))?; }
s9 = { let value = s10; rt.add(s9, value, At(0, 904, 917))? };
 } }
return Ok({ let f0 = s6; let f1 = s4; let f2 = s8; let f3 = s7; let f4 = V::int(s9); image.shape0.record([f1, f0, f3, f2, f4]) });
}

fn xsh_1_checked(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
if (s0 < (2_i64)) { return Err::<i64, Exit>({ let s2 = image.constant0.clone(); { let s3 = s0; raise("Case", "Case", "Failed", vec![("message", s2), ("code", V::int(s3))]) } });
 }
return Ok::<i64, Exit>(s0);
}

fn xsh_2_case_kept_result(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let result = { let a0 = s0; xsh_1_checked(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 1267, 1277))) }.map(V::int); rt.settle(result)? };
let mut s4 = match { let a0 = (s1.len() as i64); xsh_1_checked(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 1292, 1316))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 1292, 1317))) };
if (s0 == (7_i64)) { return unwrap(s3).map(|value| value.borrow().int());
 }
return Ok::<i64, Exit>(s4);
}

fn xsh_3_case_result_items(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = V::empty_list();
{ let item = { let result = { let a0 = s0; xsh_1_checked(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 1447, 1457))) }.map(V::int); rt.settle(result)? }; rt.list_push(&mut s3, item); }
{ let item = { let result = { let a0 = (s1.len() as i64); xsh_1_checked(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 1471, 1495))) }.map(V::int); rt.settle(result)? }; rt.list_push(&mut s3, item); }
return Ok::<i64, Exit>(rt.add(s3.borrow().count(), match unwrap(rt.list_at(s3.borrow(), (0_i64), At(0, 1517, 1525))?.to_owned()).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (40_i64) } }, At(0, 1502, 1532))?);
}

fn xsh_4_case_result_choice(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if (s1 == "") { { { let result = { let a0 = s0; xsh_1_checked(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 1628, 1638))) }.map(V::int); rt.settle(result)? } } } else { { { let result = { let a0 = (3_i64); xsh_1_checked(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 1648, 1658))) }.map(V::int); rt.settle(result)? } } });
return Ok::<i64, Exit>(rt.add(match unwrap(s3).map(|value| value.borrow().int()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; (100_i64) } }, (1_i64), At(0, 1666, 1685))?);
}

fn xsh_5_case_result_record(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let f0 = { let result = { let a0 = s0; xsh_1_checked(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 1753, 1763))) }.map(V::int); rt.settle(result)? }; let f1 = V::int((s1.len() as i64)); image.shape1.record([f0, f1]) });
}

fn xsh_6_case_unsigned_let(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let value = rt.sub(s0, (2_i64), At(0, 1863, 1868))?; rt.unsigned(value, "value", "UInt", At(0, 1846, 1869))? };
return Ok(rt.add(s3, (s1.len() as i64), At(0, 1871, 1893))?);
}

fn xsh_7_case_unsigned_assign(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let value = (s1.len() as i64); rt.unsigned(value, "value", "UInt", At(0, 1953, 1986))? };
s3 = { let value = s0; rt.unsigned(value, "assignment", "UInt", At(0, 1988, 1997))? };
s3 = { let value = { let value = (1_i64); rt.sub(s3, value, At(0, 1999, 2009))? }; rt.unsigned(value, "assignment", "UInt", At(0, 1999, 2009))? };
return Ok(s3);
}

fn xsh_8_case_parts(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok(rt.add((rt.split(s1, "")).borrow().count(), rt.mul((rt.split(s1, ",")).borrow().count(), s0, At(0, 2088, 2113))?, At(0, 2065, 2113))?);
}

fn xsh_9_case_call_order(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; xsh_1_checked(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 2265, 2275))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2265, 2276))) }; let right = match { let a0 = rt.sub((s1.len() as i64), (1_i64), At(0, 2287, 2306))?; xsh_1_checked(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 2279, 2307))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2279, 2308))) }; rt.add(left, right, At(0, 2265, 2308))? });
}

fn xsh_10_case_written_list(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::list(vec![V::int(s0), V::int((2_i64))]);
{ let list = s3.clone(); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 2463, 2546))?; position += 1; let mut s4 = value.int(); { let item = V::int(rt.add(s4, (s1.len() as i64), At(0, 2500, 2523))?); rt.list_push(&mut s3, item); }
{ let key = (0_i64); let value = V::int((9_i64)); rt.list_store(&mut s3, key, value, At(0, 2529, 2543))?; }
 } }
return Ok(s3);
}

fn xsh_11_case_kept_items(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::list(vec![rt.split(s1, ","), V::list(vec![V::str(s1)])]);
return Ok({ let mut items = Vec::new(); { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 2662, 2677))?; position += 1; let mut s4 = value; { let list = s4; let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 2678, 2693))?; position += 1; let mut s5 = value; if ((s5.text().len() as i64) != s0) { let item = s5.to_owned(); items.push(item); } } } } } V::list(items) });
}

fn xsh_12_case_guard(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, ",");
let mut s4 = match s3.borrow().get(s0) { Some(value) => value.to_owned(), None => { return Ok(image.constant1.clone());
 unreachable!("a guard body that ends") } };
return Ok(s4);
}

fn xsh_13_case_find(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok(match find(s1, "b") { None => { s0 }, Some(value) => { let s3 = value; { rt.mul({ let s4 = s3; s4 }, (2_i64), At(0, 2953, 2966))? } } });
}

fn xsh_14_case_edges(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if s1.starts_with("a") { { (1_i64) } } else { { (0_i64) } });
let mut s4 = (if s1.ends_with("b") { { (2_i64) } } else { { (0_i64) } });
return Ok(rt.add(rt.add(s3, s4, At(0, 3224, 3236))?, s0, At(0, 3224, 3240))?);
}

fn xsh_15_propagated(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; xsh_1_checked(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 3380, 3390))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3380, 3391))) }; let right = (1_i64); rt.add(left, right, At(0, 3380, 3395))? });
}

fn xsh_16_returned(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
return { let a0 = rt.sub(s0, (1_i64), At(0, 3450, 3455))?; xsh_15_propagated(rt, image, a0).map_err(|exit| rt.left(exit, 15, At(0, 3439, 3456))) };
}

fn xsh_17_held(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let mut s2 = { let result = { let a0 = s0; xsh_15_propagated(rt, image, a0).map_err(|exit| rt.left(exit, 15, At(0, 3510, 3523))) }.map(V::int); rt.settle(result)? };
return unwrap(s2).map(|value| value.borrow().int());
}

fn xsh_18_stated(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<(), Exit> {
if (match { let a0 = s0; xsh_16_returned(rt, image, a0).map_err(|exit| rt.left(exit, 16, At(0, 3589, 3600))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3589, 3601))) } < (0_i64)) { return Err::<(), Exit>(failure("negative"));
 }
return Ok(());
}

fn xsh_19_case_path_returned(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; xsh_16_returned(rt, image, a0).map_err(|exit| rt.left(exit, 16, At(0, 3674, 3685))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3674, 3686))) }; let right = match { let a0 = (s1.len() as i64); xsh_16_returned(rt, image, a0).map_err(|exit| rt.left(exit, 16, At(0, 3689, 3714))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3689, 3715))) }; rt.add(left, right, At(0, 3674, 3715))? });
}

fn xsh_20_case_path_kept(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; xsh_17_held(rt, image, a0).map_err(|exit| rt.left(exit, 17, At(0, 3781, 3788))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3781, 3789))) }; let right = match { let a0 = (s1.len() as i64); xsh_17_held(rt, image, a0).map_err(|exit| rt.left(exit, 17, At(0, 3792, 3813))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3792, 3814))) }; rt.add(left, right, At(0, 3781, 3814))? });
}

fn xsh_21_case_path_stated(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
match { let a0 = s0; xsh_18_stated(rt, image, a0).map_err(|exit| rt.left(exit, 18, At(0, 3887, 3896))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3887, 3897))) };
match { let a0 = (s1.len() as i64); xsh_18_stated(rt, image, a0).map_err(|exit| rt.left(exit, 18, At(0, 3899, 3922))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3899, 3923))) };
return Ok::<i64, Exit>(s0);
}

fn xsh_22_case_path_handled(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; xsh_16_returned(rt, image, a0).map_err(|exit| rt.left(exit, 16, At(0, 4082, 4093))) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; match { let a0 = s0; xsh_1_checked(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 4097, 4107))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4097, 4108))) } } }; let right = (s1.len() as i64); rt.add(left, right, At(0, 4081, 4127))? });
}

fn xsh_23_case_path_unpropagated(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
if (s1 == "") { return { let a0 = s0; xsh_1_checked(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 4205, 4215))) };
 }
return { let a0 = s0; xsh_16_returned(rt, image, a0).map_err(|exit| rt.left(exit, 16, At(0, 4234, 4245))) };
}

fn xsh_24_case_spin(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (0_i64);
while ((s1 == "spin") || ((s3 < s0) && (s3 < (3_i64)))) { rt.poll(At(0, 4309, 4406))?; s3 = (if (s3 < (1000_i64)) { { rt.add(s3, (1_i64), At(0, 4383, 4391))? } } else { { (0_i64) } });
 }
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
];
