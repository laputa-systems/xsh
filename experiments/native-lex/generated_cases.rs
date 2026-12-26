use xsh::native_lex::{
    At, Case, Exit, NativeEntry, R, Requirement, Runtime, Shape, V, failure, find, present, raise, settle, text_in, unwrap,
};

pub struct Image {
    shape0: Shape<5>,
    shape1: Shape<2>,
    shape2: Shape<2>,
    shape3: Shape<3>,
    shape4: Shape<4>,
    shape5: Shape<2>,
    constant0: V,
    constant1: V,
}

impl Image {
    pub fn new(rt: &Runtime<'_>) -> Result<Self, String> {
        Ok(Self {
            shape0: rt.shape(["after", "before", "counts", "kept", "total"]),
            shape1: rt.shape(["first", "second"]),
            shape2: rt.shape(["left", "right"]),
            shape3: rt.shape(["left", "middle", "right"]),
            shape4: rt.shape(["flag", "left", "right", "word"]),
            shape5: rt.shape(["first", "rows"]),
            constant0: V::str("low"),
            constant1: V::str("none"),
        })
    }
}

#[derive(Clone)]
pub struct Rec0 {
    pub f0: V,
    pub f1: V,
    pub f2: V,
    pub f3: V,
    pub f4: i64,
}
impl Rec0 {
    pub fn into_v(self, image: &Image) -> V { image.shape0.record([self.f0, self.f1, self.f2, self.f3, V::int(self.f4)]) }
}

#[derive(Clone, Copy)]
pub struct Rec1 {
    pub f0: i64,
    pub f1: i64,
}
impl Rec1 {
    pub fn into_v(self, image: &Image) -> V { image.shape2.record([V::int(self.f0), V::int(self.f1)]) }
}

#[derive(Clone, Copy)]
pub struct Rec2 {
    pub f0: i64,
    pub f1: i64,
    pub f2: i64,
}
impl Rec2 {
    pub fn into_v(self, image: &Image) -> V { image.shape3.record([V::int(self.f0), V::int(self.f1), V::int(self.f2)]) }
}

#[derive(Clone)]
pub struct Rec3 {
    pub f0: bool,
    pub f1: i64,
    pub f2: i64,
    pub f3: V,
}
impl Rec3 {
    pub fn into_v(self, image: &Image) -> V { image.shape4.record([V::bool(self.f0), V::int(self.f1), V::int(self.f2), self.f3]) }
}

#[derive(Clone)]
pub struct Rec4 {
    pub f0: i64,
    pub f1: V,
}
impl Rec4 {
    pub fn into_v(self, image: &Image) -> V { image.shape5.record([V::int(self.f0), self.f1]) }
}

pub fn xsh_0(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<Rec0, Exit> {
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
return Ok({ let f0 = s6; let f1 = s4; let f2 = s8; let f3 = s7; let f4 = s9; Rec0 { f0: f1, f1: f0, f2: f3, f3: f2, f4: f4 } });
}

pub fn xsh_1(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
if (s0 < (2_i64)) { return Err::<i64, Exit>({ let s2 = image.constant0.clone(); { let s3 = s0; raise("Case", "Case", "Failed", vec![("message", s2), ("code", V::int(s3))]) } });
 }
return Ok::<i64, Exit>(s0);
}

pub fn xsh_2(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = settle({ let a0 = s0; xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 1267, 1277))) }.map(V::int))?;
let mut s4 = match { let a0 = (s1.len() as i64); xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 1292, 1316))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 1292, 1317))) };
if (s0 == (7_i64)) { return unwrap(s3).map(|value| value.borrow().int());
 }
return Ok::<i64, Exit>(s4);
}

pub fn xsh_3(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = V::empty_list();
{ let item = settle({ let a0 = s0; xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 1447, 1457))) }.map(V::int))?; rt.list_push(&mut s3, item); }
{ let item = settle({ let a0 = (s1.len() as i64); xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 1471, 1495))) }.map(V::int))?; rt.list_push(&mut s3, item); }
return Ok::<i64, Exit>(rt.add(s3.borrow().count(), match unwrap(rt.list_at(s3.borrow(), (0_i64), At(0, 1517, 1525))?.to_owned()).map(|value| value.borrow().int()) { Ok(value) => value, Err(Exit::Raised(_)) => (40_i64), Err(fault) => return Err(fault) }, At(0, 1502, 1532))?);
}

pub fn xsh_4(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if (s1 == "") { { settle({ let a0 = s0; xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 1628, 1638))) }.map(V::int))? } } else { { settle({ let a0 = (3_i64); xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 1648, 1658))) }.map(V::int))? } });
return Ok::<i64, Exit>(rt.add(match unwrap(s3).map(|value| value.borrow().int()) { Ok(value) => value, Err(Exit::Raised(_)) => (100_i64), Err(fault) => return Err(fault) }, (1_i64), At(0, 1666, 1685))?);
}

pub fn xsh_5(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok({ let f0 = settle({ let a0 = s0; xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 1753, 1763))) }.map(V::int))?; let f1 = V::int((s1.len() as i64)); image.shape1.record([f0, f1]) });
}

pub fn xsh_6(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let value = rt.sub(s0, (2_i64), At(0, 1863, 1868))?; rt.unsigned(value, "value", "UInt", At(0, 1846, 1869))? };
return Ok(rt.add(s3, (s1.len() as i64), At(0, 1871, 1893))?);
}

pub fn xsh_7(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let value = (s1.len() as i64); rt.unsigned(value, "value", "UInt", At(0, 1953, 1986))? };
s3 = { let value = s0; rt.unsigned(value, "assignment", "UInt", At(0, 1988, 1997))? };
s3 = { let value = { let value = (1_i64); rt.sub(s3, value, At(0, 1999, 2009))? }; rt.unsigned(value, "assignment", "UInt", At(0, 1999, 2009))? };
return Ok(s3);
}

pub fn xsh_8(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok(rt.add((rt.split(s1, "")).borrow().count(), rt.mul((rt.split(s1, ",")).borrow().count(), s0, At(0, 2088, 2113))?, At(0, 2065, 2113))?);
}

pub fn xsh_9(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 2265, 2275))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2265, 2276))) }; let right = match { let a0 = rt.sub((s1.len() as i64), (1_i64), At(0, 2287, 2306))?; xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 2279, 2307))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2279, 2308))) }; rt.add(left, right, At(0, 2265, 2308))? });
}

pub fn xsh_10(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::list(vec![V::int(s0), V::int((2_i64))]);
{ let list = s3.clone(); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 2463, 2546))?; position += 1; let mut s4 = value.int(); { let item = V::int(rt.add(s4, (s1.len() as i64), At(0, 2500, 2523))?); rt.list_push(&mut s3, item); }
{ let key = (0_i64); let value = V::int((9_i64)); rt.list_store(&mut s3, key, value, At(0, 2529, 2543))?; }
 } }
return Ok(s3);
}

pub fn xsh_11(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = V::list(vec![rt.split(s1, ","), V::list(vec![V::str(s1)])]);
return Ok({ let mut items = Vec::new(); { let list = s3.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 2662, 2677))?; position += 1; let mut s4 = value; { let list = s4; let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 2678, 2693))?; position += 1; let mut s5 = value; if ((s5.text().len() as i64) != s0) { let item = s5.to_owned(); items.push(item); } } } } } V::list(items) });
}

pub fn xsh_12(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, ",");
let mut s4 = match s3.borrow().get(s0) { Some(value) => value.to_owned(), None => { return Ok(image.constant1.clone());
 unreachable!("a guard body that ends") } };
return Ok(s4);
}

pub fn xsh_13(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok(match find(s1, "b") { None => { s0 }, Some(value) => { let s3 = value; { rt.mul({ let s4 = s3; s4 }, (2_i64), At(0, 2953, 2966))? } } });
}

pub fn xsh_14(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (if s1.starts_with("a") { { (1_i64) } } else { { (0_i64) } });
let mut s4 = (if s1.ends_with("b") { { (2_i64) } } else { { (0_i64) } });
return Ok(rt.add(rt.add(s3, s4, At(0, 3224, 3236))?, s0, At(0, 3224, 3240))?);
}

pub fn xsh_15(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 3380, 3390))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3380, 3391))) }; let right = (1_i64); rt.add(left, right, At(0, 3380, 3395))? });
}

pub fn xsh_16(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
return { let a0 = rt.sub(s0, (1_i64), At(0, 3450, 3455))?; xsh_15(rt, image, a0).map_err(|exit| rt.left(exit, 15, At(0, 3439, 3456))) };
}

pub fn xsh_17(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<i64, Exit> {
let mut s2 = settle({ let a0 = s0; xsh_15(rt, image, a0).map_err(|exit| rt.left(exit, 15, At(0, 3510, 3523))) }.map(V::int))?;
return unwrap(s2).map(|value| value.borrow().int());
}

pub fn xsh_18(rt: &mut Runtime<'_>, image: &Image, s0: i64) -> Result<(), Exit> {
if (match { let a0 = s0; xsh_16(rt, image, a0).map_err(|exit| rt.left(exit, 16, At(0, 3589, 3600))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3589, 3601))) } < (0_i64)) { return Err::<(), Exit>(failure("negative"));
 }
return Ok(());
}

pub fn xsh_19(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; xsh_16(rt, image, a0).map_err(|exit| rt.left(exit, 16, At(0, 3674, 3685))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3674, 3686))) }; let right = match { let a0 = (s1.len() as i64); xsh_16(rt, image, a0).map_err(|exit| rt.left(exit, 16, At(0, 3689, 3714))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3689, 3715))) }; rt.add(left, right, At(0, 3674, 3715))? });
}

pub fn xsh_20(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; xsh_17(rt, image, a0).map_err(|exit| rt.left(exit, 17, At(0, 3781, 3788))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3781, 3789))) }; let right = match { let a0 = (s1.len() as i64); xsh_17(rt, image, a0).map_err(|exit| rt.left(exit, 17, At(0, 3792, 3813))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3792, 3814))) }; rt.add(left, right, At(0, 3781, 3814))? });
}

pub fn xsh_21(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
match { let a0 = s0; xsh_18(rt, image, a0).map_err(|exit| rt.left(exit, 18, At(0, 3887, 3896))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3887, 3897))) };
match { let a0 = (s1.len() as i64); xsh_18(rt, image, a0).map_err(|exit| rt.left(exit, 18, At(0, 3899, 3922))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3899, 3923))) };
return Ok::<i64, Exit>(s0);
}

pub fn xsh_22(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
return Ok::<i64, Exit>({ let left = match { let a0 = s0; xsh_16(rt, image, a0).map_err(|exit| rt.left(exit, 16, At(0, 4082, 4093))) } { Ok(value) => value, Err(Exit::Raised(_)) => match { let a0 = s0; xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 4097, 4107))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4097, 4108))) }, Err(fault) => return Err(fault) }; let right = (s1.len() as i64); rt.add(left, right, At(0, 4081, 4127))? });
}

pub fn xsh_23(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
if (s1 == "") { return { let a0 = s0; xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 4205, 4215))) };
 }
return { let a0 = s0; xsh_16(rt, image, a0).map_err(|exit| rt.left(exit, 16, At(0, 4234, 4245))) };
}

pub fn xsh_24(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = (0_i64);
while ((s1 == "spin") || ((s3 < s0) && (s3 < (3_i64)))) { rt.poll(At(0, 4309, 4406))?; s3 = (if (s3 < (1000_i64)) { { rt.add(s3, (1_i64), At(0, 4383, 4391))? } } else { { (0_i64) } });
 }
return Ok(s3);
}

pub fn xsh_26(rt: &mut Runtime<'_>, image: &Image, s0: &Rec1) -> Result<Rec1, Exit> {
return Ok({ let f0 = rt.add(s0.f1, (1_i64), At(0, 5668, 5681))?; let f1 = rt.add(s0.f0, (2_i64), At(0, 5689, 5701))?; Rec1 { f0: f1, f1: f0 } });
}

pub fn xsh_27(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<Rec1, Exit> {
let mut s3 = { let f0 = (s1.len() as i64); let f1 = s0; Rec1 { f0: f1, f1: f0 } };
let mut s4 = (0_i64);
while (s4 < (3_i64)) { rt.poll(At(0, 5827, 5881))?; s3 = { let a0 = &s3; xsh_26(rt, image, a0) }?;
s4 = { let value = (1_i64); rt.add(s4, value, At(0, 5869, 5879))? };
 }
return Ok(s3);
}

pub fn xsh_30(rt: &mut Runtime<'_>, image: &Image, s0: &Rec2) -> Result<Rec2, Exit> {
return Ok({ let f0 = rt.add(s0.f2, (1_i64), At(0, 6299, 6312))?; let f1 = rt.add(s0.f0, (1_i64), At(0, 6320, 6332))?; let f2 = rt.add(s0.f1, (1_i64), At(0, 6342, 6356))?; Rec2 { f0: f1, f1: f2, f2: f0 } });
}

pub fn xsh_31(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<Rec2, Exit> {
return Ok({ let a0 = { let f0 = (s1.len() as i64); let f1 = s0; let f2 = s0; Rec2 { f0: f2, f1: f1, f2: f0 } }; xsh_30(rt, image, &a0) }?);
}

pub fn xsh_32(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<Rec1, Exit> {
return Ok({ let f0 = rt.add(s0, (1_i64), At(0, 6707, 6712))?; let f1 = rt.add(rt.add(s0, (s1.len() as i64), At(0, 6720, 6739))?, (2_i64), At(0, 6720, 6743))?; Rec1 { f0: f1, f1: f0 } });
}

pub fn xsh_33(rt: &mut Runtime<'_>, image: &Image, s0: &Rec3) -> Result<Rec3, Exit> {
return Ok({ let f0 = s0.f3.borrow().to_owned(); let f1 = (s0.f1 == s0.f2); let f2 = s0.f2; let f3 = s0.f1; Rec3 { f0: f1, f1: f3, f2: f2, f3: f0 } });
}

pub fn xsh_34(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<Rec3, Exit> {
let mut s3 = { let f0 = V::str(s1); let f1 = (s1.len() as i64); let f2 = s0; let f3 = false; Rec3 { f0: f3, f1: f2, f2: f1, f3: f0 } };
return Ok({ let a0 = &s3; xsh_33(rt, image, a0) }?);
}

pub fn xsh_35(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<i64, Exit> {
let mut s3 = { let a0 = { let f0 = (s1.len() as i64); let f1 = s0; Rec1 { f0: f1, f1: f0 } }; xsh_26(rt, image, &a0) }?;
let mut s4 = V::list(vec![(s3.clone()).into_v(image)]);
return Ok(rt.add(image.shape2.field(rt.list_at(s4.borrow(), (0_i64), At(0, 7243, 7250))?, 0, At(0, 7243, 7255), rt)?.int(), image.shape2.field(rt.list_at(s4.borrow(), (0_i64), At(0, 7258, 7265))?, 1, At(0, 7258, 7271), rt)?.int(), At(0, 7243, 7271))?);
}

pub fn xsh_36(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
if (s0 < (0_i64)) { return Err::<V, Exit>(failure("negative item"));
 }
return Ok::<V, Exit>({ let f0 = V::str(s1); let f1 = V::bool((s0 == (0_i64))); let f2 = V::int(rt.add(s0, (1_i64), At(0, 7563, 7568))?); let f3 = V::int(rt.add(s0, (2_i64), At(0, 7576, 7581))?); image.shape4.record([f1, f3, f2, f0]) });
}

pub fn xsh_37(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<V, Exit> {
return Ok::<V, Exit>({ let mut items = Vec::new(); { let list = V::list(vec![V::int(s0), V::int((0_i64))]); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 7700, 7715))?; position += 1; let mut s3 = value.int(); let item = match { let a0 = s3; let a1 = s1; xsh_36(rt, image, a0, a1).map_err(|exit| rt.left(exit, 36, At(0, 7673, 7698))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 7673, 7699))) }; items.push(item); } } V::list(items) });
}

pub fn xsh_38(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<Rec3, Exit> {
if (s0 < (0_i64)) { return Err::<Rec3, Exit>(failure("negative item"));
 }
return Ok::<Rec3, Exit>({ let f0 = V::str(s1); let f1 = (s0 == (0_i64)); let f2 = rt.add(s0, (1_i64), At(0, 7861, 7866))?; let f3 = rt.add(s0, (2_i64), At(0, 7874, 7879))?; Rec3 { f0: f1, f1: f3, f2: f2, f3: f0 } });
}

pub fn xsh_39(rt: &mut Runtime<'_>, image: &Image, s0: i64, s1: &str) -> Result<Rec4, Exit> {
let mut s3 = match { let a0 = s0; let a1 = s1; xsh_38(rt, image, a0, a1).map_err(|exit| rt.left(exit, 38, At(0, 8042, 8068))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 8042, 8069))) };
let mut s5 = { let mut items = Vec::new(); { let list = V::list(vec![V::int((0_i64)), V::int(s0)]); let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 8112, 8127))?; position += 1; let mut s4 = value.int(); let item = match { let a0 = s4; let a1 = s1; xsh_38(rt, image, a0, a1).map_err(|exit| rt.left(exit, 38, At(0, 8084, 8110))) }.map(|v| v.into_v(image)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 8084, 8111))) }; items.push(item); } } V::list(items) };
return Ok::<Rec4, Exit>({ let f0 = s3.f1; let f1 = s5; Rec4 { f0: f0, f1: f1 } });
}
pub use xsh_0 as xsh_case_copies;
pub use xsh_2 as xsh_case_kept_result;
pub use xsh_3 as xsh_case_result_items;
pub use xsh_4 as xsh_case_result_choice;
pub use xsh_5 as xsh_case_result_record;
pub use xsh_6 as xsh_case_unsigned_let;
pub use xsh_7 as xsh_case_unsigned_assign;
pub use xsh_8 as xsh_case_parts;
pub use xsh_9 as xsh_case_call_order;
pub use xsh_10 as xsh_case_written_list;
pub use xsh_11 as xsh_case_kept_items;
pub use xsh_12 as xsh_case_guard;
pub use xsh_13 as xsh_case_find;
pub use xsh_14 as xsh_case_edges;
pub use xsh_19 as xsh_case_path_returned;
pub use xsh_20 as xsh_case_path_kept;
pub use xsh_21 as xsh_case_path_stated;
pub use xsh_22 as xsh_case_path_handled;
pub use xsh_23 as xsh_case_path_unpropagated;
pub use xsh_24 as xsh_case_spin;
pub use xsh_27 as xsh_case_layout_pair;
pub use xsh_31 as xsh_case_layout_triple;
pub use xsh_32 as xsh_case_layout_field_order;
pub use xsh_34 as xsh_case_layout_mixed;
pub use xsh_35 as xsh_case_layout_boxed_field;
pub use xsh_37 as xsh_case_layout_direct_boxed;
pub use xsh_39 as xsh_case_layout_mixed_consumer;

pub const CASES: &[Case<Image>] = &[
    Case { name: "case_copies", fallible: true, run: |rt, image, number, text| xsh_case_copies(rt, image, number, text).map(|v| v.into_v(image)) },
    Case { name: "case_kept_result", fallible: true, run: |rt, image, number, text| xsh_case_kept_result(rt, image, number, text).map(V::int) },
    Case { name: "case_result_items", fallible: true, run: |rt, image, number, text| xsh_case_result_items(rt, image, number, text).map(V::int) },
    Case { name: "case_result_choice", fallible: true, run: |rt, image, number, text| xsh_case_result_choice(rt, image, number, text).map(V::int) },
    Case { name: "case_result_record", fallible: false, run: |rt, image, number, text| xsh_case_result_record(rt, image, number, text) },
    Case { name: "case_unsigned_let", fallible: false, run: |rt, image, number, text| xsh_case_unsigned_let(rt, image, number, text).map(V::int) },
    Case { name: "case_unsigned_assign", fallible: false, run: |rt, image, number, text| xsh_case_unsigned_assign(rt, image, number, text).map(V::int) },
    Case { name: "case_parts", fallible: false, run: |rt, image, number, text| xsh_case_parts(rt, image, number, text).map(V::int) },
    Case { name: "case_call_order", fallible: true, run: |rt, image, number, text| xsh_case_call_order(rt, image, number, text).map(V::int) },
    Case { name: "case_written_list", fallible: false, run: |rt, image, number, text| xsh_case_written_list(rt, image, number, text) },
    Case { name: "case_kept_items", fallible: false, run: |rt, image, number, text| xsh_case_kept_items(rt, image, number, text) },
    Case { name: "case_guard", fallible: false, run: |rt, image, number, text| xsh_case_guard(rt, image, number, text) },
    Case { name: "case_find", fallible: false, run: |rt, image, number, text| xsh_case_find(rt, image, number, text).map(V::int) },
    Case { name: "case_edges", fallible: false, run: |rt, image, number, text| xsh_case_edges(rt, image, number, text).map(V::int) },
    Case { name: "case_path_returned", fallible: true, run: |rt, image, number, text| xsh_case_path_returned(rt, image, number, text).map(V::int) },
    Case { name: "case_path_kept", fallible: true, run: |rt, image, number, text| xsh_case_path_kept(rt, image, number, text).map(V::int) },
    Case { name: "case_path_stated", fallible: true, run: |rt, image, number, text| xsh_case_path_stated(rt, image, number, text).map(V::int) },
    Case { name: "case_path_handled", fallible: true, run: |rt, image, number, text| xsh_case_path_handled(rt, image, number, text).map(V::int) },
    Case { name: "case_path_unpropagated", fallible: true, run: |rt, image, number, text| xsh_case_path_unpropagated(rt, image, number, text).map(V::int) },
    Case { name: "case_spin", fallible: false, run: |rt, image, number, text| xsh_case_spin(rt, image, number, text).map(V::int) },
    Case { name: "case_layout_pair", fallible: false, run: |rt, image, number, text| xsh_case_layout_pair(rt, image, number, text).map(|v| v.into_v(image)) },
    Case { name: "case_layout_triple", fallible: false, run: |rt, image, number, text| xsh_case_layout_triple(rt, image, number, text).map(|v| v.into_v(image)) },
    Case { name: "case_layout_field_order", fallible: false, run: |rt, image, number, text| xsh_case_layout_field_order(rt, image, number, text).map(|v| v.into_v(image)) },
    Case { name: "case_layout_mixed", fallible: false, run: |rt, image, number, text| xsh_case_layout_mixed(rt, image, number, text).map(|v| v.into_v(image)) },
    Case { name: "case_layout_boxed_field", fallible: false, run: |rt, image, number, text| xsh_case_layout_boxed_field(rt, image, number, text).map(V::int) },
    Case { name: "case_layout_direct_boxed", fallible: true, run: |rt, image, number, text| xsh_case_layout_direct_boxed(rt, image, number, text) },
    Case { name: "case_layout_mixed_consumer", fallible: true, run: |rt, image, number, text| xsh_case_layout_mixed_consumer(rt, image, number, text).map(|v| v.into_v(image)) },
];
