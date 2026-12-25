use xsh::native_lex::{At, Exit, Runtime, Shape, V, find, text_in};

pub struct Image {
    shape0: Shape<5>,
}

impl Image {
    pub fn new(rt: &Runtime<'_>) -> Self { Self { shape0: rt.shape(["after", "before", "counts", "kept", "total"]), } }
}

pub fn xsh_copies(rt: &mut Runtime<'_>, image: &Image, s0: &str, s1: &str) -> Result<V, Exit> {
let mut s3 = rt.split(s1, "");
let mut s4 = V::empty_list();
let mut s5 = (0_i64);
while (s5 < s3.borrow().count()) { rt.poll(At(336, 397))?; { let item = V::int(s5); rt.list_push(&mut s4, item); }
s5 = rt.add(s5, (1_i64), At(384, 395))?;
 }
if (s0 == "value first") { { let key = rt.add(s5, (1_i64), At(433, 443))?; let value = V::int(rt.add((9223372036854775807_i64), s5, At(447, 475))?); rt.list_store(&mut s4, key, value, At(427, 475))?; }
 }
if (s0 == "key first") { { let key = rt.add((9223372036854775807_i64), s5, At(511, 539))?; let value = V::int(rt.list_at(s4.borrow(), rt.add(s5, (1_i64), At(549, 559))?, At(543, 560))?.int()); rt.list_store(&mut s4, key, value, At(505, 560))?; }
 }
if (s0 == "left first") { s5 = rt.sub(rt.list_at(s4.borrow(), rt.add(s5, (1_i64), At(606, 616))?, At(600, 617))?.int(), rt.list_at(s4.borrow(), rt.add(s5, (2_i64), At(626, 636))?, At(620, 637))?.int(), At(600, 637))?;
 }
let mut s6 = s4.clone();
{ let key = (0_i64); let value = V::int((100_i64)); rt.list_store(&mut s4, key, value, At(663, 678))?; }
{ let item = V::int((200_i64)); rt.list_push(&mut s4, item); }
let mut s7 = V::empty_map();
{ let key = (1_i64); let value = V::int((1_i64)); rt.int_map_store(&mut s7, key, value); }
let mut s8 = s7.clone();
{ let key = (1_i64); let value = V::int((2_i64)); rt.int_map_store(&mut s7, key, value); }
{ let key = (2_i64); let value = V::int((3_i64)); rt.int_map_store(&mut s7, key, value); }
let mut s9 = (0_i64);
{ let list = s4.clone(); let mut position = 0; while let Some(item) = list.borrow().get(position) { rt.poll(At(814, 866))?; position += 1; let mut s10 = item.int(); { let key = (1_i64); let value = V::int(s10); rt.list_store(&mut s4, key, value, At(834, 850))?; }
s9 = rt.add(s9, s10, At(851, 864))?;
 } }
return Ok({ let f0 = s6.clone(); let f1 = s4.clone(); let f2 = s8.clone(); let f3 = s7.clone(); let f4 = V::int(s9); image.shape0.record([f1, f0, f3, f2, f4]) });
}
