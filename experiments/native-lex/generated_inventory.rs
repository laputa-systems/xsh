use xsh::native_lex::{
    At, Case, Exit, NativeEntry, R, Requirement, Runtime, Shape, V, failure, find, present, raise, settle, text_in, unwrap,
};

pub struct Image {
    shape0: Shape<2>,
    shape1: Shape<3>,
    shape2: Shape<4>,
    shape3: Shape<11>,
    shape4: Shape<2>,
    shape5: Shape<11>,
    shape6: Shape<4>,
    shape7: Shape<10>,
    constant0: V,
    constant1: V,
    constant2: V,
    constant3: V,
    constant4: V,
    constant5: V,
    check0: Requirement,
    check1: Requirement,
    check2: Requirement,
    check3: Requirement,
    check4: Requirement,
    check5: Requirement,
    check6: Requirement,
    check7: Requirement,
}

impl Image {
    pub fn new(rt: &Runtime<'_>) -> Result<Self, String> {
        Ok(Self {
            shape0: rt.shape(["blob", "path"]),
            shape1: rt.shape(["directory", "ecosystem", "id"]),
            shape2: rt.shape(["display_name", "ecosystem", "name", "purl"]),
            shape3: rt.shape(["commit", "component", "context", "first_party", "id", "purl", "registry_url", "repository_url", "source_kind", "vcs_url", "version"]),
            shape4: rt.shape(["locator", "path"]),
            shape5: rt.shape(["condition", "constraint", "evidence", "from_id", "optional", "relation", "resolution", "resolved_version", "scope", "source_kind", "to_id"]),
            shape6: rt.shape(["kind", "locator", "message", "path"]),
            shape7: rt.shape(["components", "edges", "inputs", "inputs_fingerprint", "instances", "issues", "projects", "repository", "schema", "tags"]),
            constant0: V::list(vec![V::str("cargo"), V::str("pypi"), V::str("npm"), V::str("golang"), V::str("swift"), V::str("github"), V::str("docker"), V::str("apk"), V::str("generic"), V::str("local"), V::str("toolchain"), V::str("system"), V::str("service"), V::str("artifact"), V::str("git"), V::str("command")]),
            constant1: V::list(vec![V::str("registry"), V::str("git"), V::str("path"), V::str("workspace"), V::str("url"), V::str("vendored"), V::str("image")]),
            constant2: V::list(vec![V::str("direct"), V::str("transitive")]),
            constant3: V::list(vec![V::str("runtime"), V::str("dev"), V::str("build"), V::str("test"), V::str("optional"), V::str("peer"), V::str("ci"), V::str("toolchain"), V::str("image"), V::str("system"), V::str("service")]),
            constant4: V::list(vec![V::str("resolved"), V::str("conditional"), V::str("declared_only"), V::str("unknown"), V::str("unsupported")]),
            constant5: V::list(vec![V::str("checkout_missing"), V::str("origin_mismatch"), V::str("default_ref_missing"), V::str("git_failure"), V::str("parse_error"), V::str("lock_mismatch"), V::str("missing_lock"), V::str("unsupported_format"), V::str("dynamic_value"), V::str("symlink_skipped"), V::str("submodule"), V::str("vendored_unknown"), V::str("non_utf8")]),
            check0: rt.requirement(1, 7)?,
            check1: rt.requirement(2, 19)?,
            check2: rt.requirement(3, 39)?,
            check3: rt.requirement(4, 52)?,
            check4: rt.requirement(5, 68)?,
            check5: rt.requirement(14, 324)?,
            check6: rt.requirement(14, 333)?,
            check7: rt.requirement(14, 342)?,
        })
    }
}

#[derive(Clone)]
pub struct Rec0 {
    pub f0: V,
    pub f1: V,
    pub f2: V,
    pub f3: V,
    pub f4: V,
    pub f5: V,
    pub f6: V,
    pub f7: V,
    pub f8: i64,
    pub f9: V,
}
impl Rec0 {
    pub fn into_v(self, image: &Image) -> V { image.shape7.record([self.f0, self.f1, self.f2, self.f3, self.f4, self.f5, self.f6, self.f7, V::int(self.f8), self.f9]) }
}

pub fn xsh_0(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<V, Exit> {
return Ok(match s0.text_entry(s1) { Some(value) => value.to_owned(), None => V::null() });
}

pub fn xsh_1(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = match { let value = s0.to_owned(); rt.require(value, &image.check0, At(0, 1817, 1838)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<V, Exit>(failure("dependency inventory record is not an object"));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
return Ok::<V, Exit>(s2);
}

pub fn xsh_2(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let value = { let a0 = s0; let a1 = s1; xsh_0(rt, image, a0, a1) }?; rt.require(value, &image.check1, At(0, 1996, 2026)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<V, Exit>(failure(({ let mut text = String::new(); text.push_str("dependency inventory field "); text.push_str(s1); text.push_str(" is malformed"); V::string(text) }).borrow().text()));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
return Ok::<V, Exit>(s3);
}

pub fn xsh_3(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<V, Exit> {
let mut s3 = { let a0 = s0; let a1 = s1; xsh_0(rt, image, a0, a1) }?;
if s3.borrow().is_null() { return Ok::<V, Exit>(V::null());
 }
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.check2, At(0, 2263, 2280)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<V, Exit>(failure(({ let mut text = String::new(); text.push_str("dependency inventory field "); text.push_str(s1); text.push_str(" is malformed"); V::string(text) }).borrow().text()));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
return Ok::<V, Exit>(s4);
}

pub fn xsh_4(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<bool, Exit> {
let mut s3 = match { let value = { let a0 = s0; let a1 = s1; xsh_0(rt, image, a0, a1) }?; rt.require(value, &image.check3, At(0, 2444, 2475)) }.map(|value| value.borrow().bool()) { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<bool, Exit>(failure(({ let mut text = String::new(); text.push_str("dependency inventory field "); text.push_str(s1); text.push_str(" is malformed"); V::string(text) }).borrow().text()));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
return Ok::<bool, Exit>(s3);
}

pub fn xsh_5(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
if s0.is_null() { return Ok::<V, Exit>(V::empty_list());
 }
let mut s2 = match { let value = s0.to_owned(); rt.require(value, &image.check4, At(0, 2664, 2688)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<V, Exit>(failure("dependency inventory record is not a list"));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
return Ok::<V, Exit>(s2);
}

pub fn xsh_6(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str, s2: R<'_>) -> Result<V, Exit> {
let mut s4 = match { let a0 = s0; let a1 = s1; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 2857, 2873))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2857, 2874))) };
if !rt.member(s4.borrow(), s2, At(0, 2912, 2931))? { return Err::<V, Exit>(failure(({ let mut text = String::new(); text.push_str("invalid "); text.push_str(s1); text.push_str(": "); text.push_str(s4.text()); V::string(text) }).borrow().text()));
 }
return Ok::<V, Exit>(s4);
}

pub fn xsh_7(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = match { let a0 = s0; xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 3012, 3025))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3012, 3026))) };
return Ok::<V, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "path"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 3039, 3057))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3039, 3058))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "blob"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 3066, 3084))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3066, 3085))) }; image.shape0.record([f1, f0]) });
}

pub fn xsh_8(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = match { let a0 = s0; xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 3157, 3170))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3157, 3171))) };
return Ok::<V, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "id"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 3182, 3198))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3182, 3199))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "ecosystem"; let a2 = image.constant0.borrow(); xsh_6(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, 6, At(0, 3212, 3249))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3212, 3250))) }; let f2 = match { let a0 = s2.borrow(); let a1 = "directory"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 3263, 3286))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3263, 3287))) }; image.shape1.record([f2, f1, f0]) });
}

pub fn xsh_9(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = match { let a0 = s0; xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 3363, 3376))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3363, 3377))) };
return Ok::<V, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "purl"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 3395, 3413))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3395, 3414))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "ecosystem"; let a2 = image.constant0.borrow(); xsh_6(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, 6, At(0, 3431, 3468))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3431, 3469))) }; let f2 = match { let a0 = s2.borrow(); let a1 = "name"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 3481, 3499))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3481, 3500))) }; let f3 = match { let a0 = s2.borrow(); let a1 = "display_name"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 3520, 3546))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3520, 3547))) }; image.shape2.record([f3, f1, f2, f0]) });
}

pub fn xsh_10(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = match { let a0 = s0; xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 3625, 3638))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3625, 3639))) };
return Ok::<V, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "id"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 3655, 3671))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3655, 3672))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "purl"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 3684, 3702))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3684, 3703))) }; let f2 = match { let a0 = s2.borrow(); let a1 = "component"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 3720, 3743))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3720, 3744))) }; let f3 = match { let a0 = s2.borrow(); let a1 = "version"; xsh_3(rt, image, a0, a1).map_err(|exit| rt.left(exit, 3, At(0, 3759, 3789))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3759, 3790))) }; let f4 = match { let a0 = s2.borrow(); let a1 = "source_kind"; let a2 = image.constant1.borrow(); xsh_6(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, 6, At(0, 3809, 3845))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3809, 3846))) }; let f5 = match { let a0 = s2.borrow(); let a1 = "context"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 3861, 3882))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3861, 3883))) }; let f6 = match { let a0 = s2.borrow(); let a1 = "registry_url"; xsh_3(rt, image, a0, a1).map_err(|exit| rt.left(exit, 3, At(0, 3903, 3938))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3903, 3939))) }; let f7 = match { let a0 = s2.borrow(); let a1 = "repository_url"; xsh_3(rt, image, a0, a1).map_err(|exit| rt.left(exit, 3, At(0, 3961, 3998))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3961, 3999))) }; let f8 = match { let a0 = s2.borrow(); let a1 = "vcs_url"; xsh_3(rt, image, a0, a1).map_err(|exit| rt.left(exit, 3, At(0, 4014, 4044))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4014, 4045))) }; let f9 = match { let a0 = s2.borrow(); let a1 = "commit"; xsh_3(rt, image, a0, a1).map_err(|exit| rt.left(exit, 3, At(0, 4059, 4088))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4059, 4089))) }; let f10 = match { let a0 = s2.borrow(); let a1 = "first_party"; xsh_4(rt, image, a0, a1).map_err(|exit| rt.left(exit, 4, At(0, 4108, 4136))) }.map(V::bool) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4108, 4137))) }; image.shape3.record([f9, f2, f5, f10, f0, f1, f6, f7, f4, f8, f3]) });
}

pub fn xsh_11(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = match { let a0 = s0; xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 4215, 4228))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4215, 4229))) };
return Ok::<V, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "path"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 4242, 4260))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4242, 4261))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "locator"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 4272, 4293))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4272, 4294))) }; image.shape4.record([f1, f0]) });
}

pub fn xsh_12(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = match { let a0 = s0; xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 4360, 4373))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4360, 4374))) };
return Ok::<V, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "from"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 4395, 4413))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4395, 4414))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "to"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 4427, 4443))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4427, 4444))) }; let f2 = match { let a0 = s2.borrow(); let a1 = "relation"; let a2 = image.constant2.borrow(); xsh_6(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, 6, At(0, 4460, 4510))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4460, 4511))) }; let f3 = match { let a0 = s2.borrow(); let a1 = "scope"; let a2 = image.constant3.borrow(); xsh_6(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, 6, At(0, 4524, 4676))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4524, 4677))) }; let f4 = match { let a0 = s2.borrow(); let a1 = "optional"; xsh_4(rt, image, a0, a1).map_err(|exit| rt.left(exit, 4, At(0, 4693, 4718))) }.map(V::bool) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4693, 4719))) }; let f5 = match { let a0 = s2.borrow(); let a1 = "constraint"; xsh_3(rt, image, a0, a1).map_err(|exit| rt.left(exit, 3, At(0, 4737, 4770))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4737, 4771))) }; let f6 = match { let a0 = s2.borrow(); let a1 = "resolved_version"; xsh_3(rt, image, a0, a1).map_err(|exit| rt.left(exit, 3, At(0, 4795, 4834))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4795, 4835))) }; let f7 = match { let a0 = s2.borrow(); let a1 = "condition"; xsh_3(rt, image, a0, a1).map_err(|exit| rt.left(exit, 3, At(0, 4852, 4884))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4852, 4885))) }; let f8 = match { let a0 = s2.borrow(); let a1 = "source_kind"; let a2 = image.constant1.borrow(); xsh_6(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, 6, At(0, 4904, 4940))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4904, 4941))) }; let f9 = match { let a0 = s2.borrow(); let a1 = "resolution"; let a2 = image.constant4.borrow(); xsh_6(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, 6, At(0, 4959, 5057))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4959, 5058))) }; let f10 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "evidence"; xsh_0(rt, image, a0, a1) }?; xsh_5(rt, image, a0.borrow()).map_err(|exit| rt.left(exit, 5, At(0, 5103, 5133))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5103, 5134))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 5091, 5134))?; position += 1; let mut s3 = value; let item = match { let a0 = s3; xsh_11(rt, image, a0).map_err(|exit| rt.left(exit, 11, At(0, 5075, 5089))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5075, 5090))) }; items.push(item); } } V::list(items) }; image.shape5.record([f7, f5, f10, f0, f4, f2, f9, f6, f3, f8, f1]) });
}

pub fn xsh_13(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = match { let a0 = s0; xsh_1(rt, image, a0).map_err(|exit| rt.left(exit, 1, At(0, 5207, 5220))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5207, 5221))) };
return Ok::<V, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "kind"; let a2 = image.constant5.borrow(); xsh_6(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, 6, At(0, 5239, 5266))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5239, 5267))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "message"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 5282, 5303))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5282, 5304))) }; let f2 = match { let a0 = s2.borrow(); let a1 = "path"; xsh_3(rt, image, a0, a1).map_err(|exit| rt.left(exit, 3, At(0, 5316, 5343))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5316, 5344))) }; let f3 = match { let a0 = s2.borrow(); let a1 = "locator"; xsh_3(rt, image, a0, a1).map_err(|exit| rt.left(exit, 3, At(0, 5359, 5389))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5359, 5390))) }; image.shape6.record([f0, f3, f1, f2]) });
}

pub fn xsh_14(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<Rec0, Exit> {
let mut s2 = match { let value = s0.to_owned(); rt.require(value, &image.check5, At(0, 5559, 5583)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<Rec0, Exit>(failure("dependency inventory file is malformed"));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
let mut s3 = match { let value = { let a0 = s2.borrow(); let a1 = "tags"; xsh_0(rt, image, a0, a1) }?; rt.require(value, &image.check6, At(0, 5658, 5696)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<Rec0, Exit>(failure("dependency inventory repository file is malformed"));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
let mut s4 = match { let value = { let a0 = s2.borrow(); let a1 = "inputs"; xsh_0(rt, image, a0, a1) }?; rt.require(value, &image.check7, At(0, 5790, 5830)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<Rec0, Exit>(failure("dependency inventory repository file is malformed"));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
let mut s5 = match { let a0 = s2.borrow(); let a1 = "inputs_fingerprint"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 5923, 5955))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5923, 5956))) };
return Ok::<Rec0, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "repository"; xsh_2(rt, image, a0, a1).map_err(|exit| rt.left(exit, 2, At(0, 5980, 6004))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5980, 6005))) }; let f1 = s3; let f2 = { let mut items = Vec::new(); { let list = s4.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 6043, 6061))?; position += 1; let mut s6 = value; let item = match { let a0 = s6; xsh_7(rt, image, a0).map_err(|exit| rt.left(exit, 7, At(0, 6030, 6041))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6030, 6042))) }; items.push(item); } } V::list(items) }; let f3 = s5; let f4 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "projects"; xsh_0(rt, image, a0, a1) }?; xsh_5(rt, image, a0.borrow()).map_err(|exit| rt.left(exit, 5, At(0, 6143, 6173))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6143, 6174))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 6131, 6174))?; position += 1; let mut s7 = value; let item = match { let a0 = s7; xsh_8(rt, image, a0).map_err(|exit| rt.left(exit, 8, At(0, 6116, 6129))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6116, 6130))) }; items.push(item); } } V::list(items) }; let f5 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "components"; xsh_0(rt, image, a0, a1) }?; xsh_5(rt, image, a0.borrow()).map_err(|exit| rt.left(exit, 5, At(0, 6223, 6255))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6223, 6256))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 6211, 6256))?; position += 1; let mut s8 = value; let item = match { let a0 = s8; xsh_9(rt, image, a0).map_err(|exit| rt.left(exit, 9, At(0, 6194, 6209))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6194, 6210))) }; items.push(item); } } V::list(items) }; let f6 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "instances"; xsh_0(rt, image, a0, a1) }?; xsh_5(rt, image, a0.borrow()).map_err(|exit| rt.left(exit, 5, At(0, 6303, 6334))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6303, 6335))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 6291, 6335))?; position += 1; let mut s9 = value; let item = match { let a0 = s9; xsh_10(rt, image, a0).map_err(|exit| rt.left(exit, 10, At(0, 6275, 6289))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6275, 6290))) }; items.push(item); } } V::list(items) }; let f7 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "edges"; xsh_0(rt, image, a0, a1) }?; xsh_5(rt, image, a0.borrow()).map_err(|exit| rt.left(exit, 5, At(0, 6374, 6401))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6374, 6402))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 6362, 6402))?; position += 1; let mut s10 = value; let item = match { let a0 = s10; xsh_12(rt, image, a0).map_err(|exit| rt.left(exit, 12, At(0, 6350, 6360))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6350, 6361))) }; items.push(item); } } V::list(items) }; let f8 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "issues"; xsh_0(rt, image, a0, a1) }?; xsh_5(rt, image, a0.borrow()).map_err(|exit| rt.left(exit, 5, At(0, 6443, 6471))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6443, 6472))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 6431, 6472))?; position += 1; let mut s11 = value; let item = match { let a0 = s11; xsh_13(rt, image, a0).map_err(|exit| rt.left(exit, 13, At(0, 6418, 6429))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6418, 6430))) }; items.push(item); } } V::list(items) }; let f9 = (1_i64); Rec0 { f0: f5, f1: f7, f2: f2, f3: f3, f4: f6, f5: f8, f6: f4, f7: f0, f8: f9, f9: f1 } });
}
pub use xsh_14 as xsh_parse_repository;
