use xsh::native_lex::{
    At, Case, Exit, R, Requirement, Runtime, Shape, V, failure, find, present, raise, settle, text_in, unwrap,
};

pub struct Image {
    shape0: Shape<10>,
    shape1: Shape<2>,
    shape2: Shape<3>,
    shape3: Shape<4>,
    shape4: Shape<11>,
    shape5: Shape<11>,
    shape6: Shape<4>,
    shape7: Shape<2>,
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
            shape0: rt.shape(["components", "edges", "inputs", "inputs_fingerprint", "instances", "issues", "projects", "repository", "schema", "tags"]),
            shape1: rt.shape(["blob", "path"]),
            shape2: rt.shape(["directory", "ecosystem", "id"]),
            shape3: rt.shape(["display_name", "ecosystem", "name", "purl"]),
            shape4: rt.shape(["commit", "component", "context", "first_party", "id", "purl", "registry_url", "repository_url", "source_kind", "vcs_url", "version"]),
            shape5: rt.shape(["condition", "constraint", "evidence", "from_id", "optional", "relation", "resolution", "resolved_version", "scope", "source_kind", "to_id"]),
            shape6: rt.shape(["kind", "locator", "message", "path"]),
            shape7: rt.shape(["locator", "path"]),
            constant0: V::list(vec![V::str("checkout_missing"), V::str("origin_mismatch"), V::str("default_ref_missing"), V::str("git_failure"), V::str("parse_error"), V::str("lock_mismatch"), V::str("missing_lock"), V::str("unsupported_format"), V::str("dynamic_value"), V::str("symlink_skipped"), V::str("submodule"), V::str("vendored_unknown"), V::str("non_utf8")]),
            constant1: V::list(vec![V::str("direct"), V::str("transitive")]),
            constant2: V::list(vec![V::str("runtime"), V::str("dev"), V::str("build"), V::str("test"), V::str("optional"), V::str("peer"), V::str("ci"), V::str("toolchain"), V::str("image"), V::str("system"), V::str("service")]),
            constant3: V::list(vec![V::str("registry"), V::str("git"), V::str("path"), V::str("workspace"), V::str("url"), V::str("vendored"), V::str("image")]),
            constant4: V::list(vec![V::str("resolved"), V::str("conditional"), V::str("declared_only"), V::str("unknown"), V::str("unsupported")]),
            constant5: V::list(vec![V::str("cargo"), V::str("pypi"), V::str("npm"), V::str("golang"), V::str("swift"), V::str("github"), V::str("docker"), V::str("apk"), V::str("generic"), V::str("local"), V::str("toolchain"), V::str("system"), V::str("service"), V::str("artifact"), V::str("git"), V::str("command")]),
            check0: rt.requirement("parse_repository", 324)?,
            check1: rt.requirement("parse_repository", 333)?,
            check2: rt.requirement("parse_repository", 342)?,
            check3: rt.requirement("optional_text", 39)?,
            check4: rt.requirement("text", 19)?,
            check5: rt.requirement("object", 7)?,
            check6: rt.requirement("items", 68)?,
            check7: rt.requirement("boolean", 52)?,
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
    pub fn into_v(self, image: &Image) -> V { image.shape0.record([self.f0, self.f1, self.f2, self.f3, self.f4, self.f5, self.f6, self.f7, V::int(self.f8), self.f9]) }
}

#[derive(Clone)]
pub struct Rec1 {
    pub f0: V,
    pub f1: V,
}
impl Rec1 {
    pub fn into_v(self, image: &Image) -> V { image.shape1.record([self.f0, self.f1]) }
}

#[derive(Clone)]
pub struct Rec2 {
    pub f0: V,
    pub f1: V,
    pub f2: V,
}
impl Rec2 {
    pub fn into_v(self, image: &Image) -> V { image.shape2.record([self.f0, self.f1, self.f2]) }
}

#[derive(Clone)]
pub struct Rec3 {
    pub f0: V,
    pub f1: V,
    pub f2: V,
    pub f3: V,
}
impl Rec3 {
    pub fn into_v(self, image: &Image) -> V { image.shape3.record([self.f0, self.f1, self.f2, self.f3]) }
}

#[derive(Clone)]
pub struct Rec4 {
    pub f0: V,
    pub f1: V,
    pub f2: V,
    pub f3: bool,
    pub f4: V,
    pub f5: V,
    pub f6: V,
    pub f7: V,
    pub f8: V,
    pub f9: V,
    pub f10: V,
}
impl Rec4 {
    pub fn into_v(self, image: &Image) -> V { image.shape4.record([self.f0, self.f1, self.f2, V::bool(self.f3), self.f4, self.f5, self.f6, self.f7, self.f8, self.f9, self.f10]) }
}

#[derive(Clone)]
pub struct Rec5 {
    pub f0: V,
    pub f1: V,
    pub f2: V,
    pub f3: V,
    pub f4: bool,
    pub f5: V,
    pub f6: V,
    pub f7: V,
    pub f8: V,
    pub f9: V,
    pub f10: V,
}
impl Rec5 {
    pub fn into_v(self, image: &Image) -> V { image.shape5.record([self.f0, self.f1, self.f2, self.f3, V::bool(self.f4), self.f5, self.f6, self.f7, self.f8, self.f9, self.f10]) }
}

#[derive(Clone)]
pub struct Rec6 {
    pub f0: V,
    pub f1: V,
    pub f2: V,
    pub f3: V,
}
impl Rec6 {
    pub fn into_v(self, image: &Image) -> V { image.shape6.record([self.f0, self.f1, self.f2, self.f3]) }
}

#[derive(Clone)]
pub struct Rec7 {
    pub f0: V,
    pub f1: V,
}
impl Rec7 {
    pub fn into_v(self, image: &Image) -> V { image.shape7.record([self.f0, self.f1]) }
}

pub fn xsh_parse_repository(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<Rec0, Exit> {
let mut s2 = match { let value = s0.to_owned(); rt.require(value, &image.check0, At(5405, 5429)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<Rec0, Exit>(failure("dependency inventory file is malformed"));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
let mut s3 = match { let value = { let a0 = s2.borrow(); let a1 = "tags"; xsh_field(rt, image, a0, a1) }?; rt.require(value, &image.check1, At(5504, 5542)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<Rec0, Exit>(failure("dependency inventory repository file is malformed"));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
let mut s4 = match { let value = { let a0 = s2.borrow(); let a1 = "inputs"; xsh_field(rt, image, a0, a1) }?; rt.require(value, &image.check2, At(5636, 5676)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<Rec0, Exit>(failure("dependency inventory repository file is malformed"));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
let mut s5 = match { let a0 = s2.borrow(); let a1 = "inputs_fingerprint"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(5769, 5801))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(5769, 5802))) };
return Ok::<Rec0, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "repository"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(5826, 5850))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(5826, 5851))) }; let f1 = s3; let f2 = { let mut items = Vec::new(); { let list = s4.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(5889, 5907))?; position += 1; let mut s6 = value; let item = match { let a0 = s6; xsh_input(rt, image, a0).map_err(|exit| rt.left(exit, "input", At(5876, 5887))) }.map(|v| v.into_v(image)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(5876, 5888))) }; items.push(item); } } V::list(items) }; let f3 = s5; let f4 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "projects"; xsh_field(rt, image, a0, a1) }?; xsh_items(rt, image, a0.borrow()).map_err(|exit| rt.left(exit, "items", At(5989, 6019))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(5989, 6020))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(5977, 6020))?; position += 1; let mut s7 = value; let item = match { let a0 = s7; xsh_project(rt, image, a0).map_err(|exit| rt.left(exit, "project", At(5962, 5975))) }.map(|v| v.into_v(image)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(5962, 5976))) }; items.push(item); } } V::list(items) }; let f5 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "components"; xsh_field(rt, image, a0, a1) }?; xsh_items(rt, image, a0.borrow()).map_err(|exit| rt.left(exit, "items", At(6069, 6101))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(6069, 6102))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(6057, 6102))?; position += 1; let mut s8 = value; let item = match { let a0 = s8; xsh_component(rt, image, a0).map_err(|exit| rt.left(exit, "component", At(6040, 6055))) }.map(|v| v.into_v(image)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(6040, 6056))) }; items.push(item); } } V::list(items) }; let f6 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "instances"; xsh_field(rt, image, a0, a1) }?; xsh_items(rt, image, a0.borrow()).map_err(|exit| rt.left(exit, "items", At(6149, 6180))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(6149, 6181))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(6137, 6181))?; position += 1; let mut s9 = value; let item = match { let a0 = s9; xsh_instance(rt, image, a0).map_err(|exit| rt.left(exit, "instance", At(6121, 6135))) }.map(|v| v.into_v(image)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(6121, 6136))) }; items.push(item); } } V::list(items) }; let f7 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "edges"; xsh_field(rt, image, a0, a1) }?; xsh_items(rt, image, a0.borrow()).map_err(|exit| rt.left(exit, "items", At(6220, 6247))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(6220, 6248))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(6208, 6248))?; position += 1; let mut s10 = value; let item = match { let a0 = s10; xsh_edge(rt, image, a0).map_err(|exit| rt.left(exit, "edge", At(6196, 6206))) }.map(|v| v.into_v(image)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(6196, 6207))) }; items.push(item); } } V::list(items) }; let f8 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "issues"; xsh_field(rt, image, a0, a1) }?; xsh_items(rt, image, a0.borrow()).map_err(|exit| rt.left(exit, "items", At(6289, 6317))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(6289, 6318))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(6277, 6318))?; position += 1; let mut s11 = value; let item = match { let a0 = s11; xsh_issue(rt, image, a0).map_err(|exit| rt.left(exit, "issue", At(6264, 6275))) }.map(|v| v.into_v(image)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(6264, 6276))) }; items.push(item); } } V::list(items) }; let f9 = (1_i64); Rec0 { f0: f5, f1: f7, f2: f2, f3: f3, f4: f6, f5: f8, f6: f4, f7: f0, f8: f9, f9: f1 } });
}

pub fn xsh_issue(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<Rec6, Exit> {
let mut s2 = match { let a0 = s0; xsh_object(rt, image, a0).map_err(|exit| rt.left(exit, "object", At(5121, 5134))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(5121, 5135))) };
return Ok::<Rec6, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "kind"; let a2 = image.constant0.borrow(); xsh_choice(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "choice", At(5153, 5180))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(5153, 5181))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "message"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(5196, 5217))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(5196, 5218))) }; let f2 = match { let a0 = s2.borrow(); let a1 = "path"; xsh_optional_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "optional_text", At(5230, 5257))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(5230, 5258))) }; let f3 = match { let a0 = s2.borrow(); let a1 = "locator"; xsh_optional_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "optional_text", At(5273, 5303))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(5273, 5304))) }; Rec6 { f0: f0, f1: f3, f2: f1, f3: f2 } });
}

pub fn xsh_optional_text(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<V, Exit> {
let mut s3 = { let a0 = s0; let a1 = s1; xsh_field(rt, image, a0, a1) }?;
if s3.borrow().is_null() { return Ok::<V, Exit>(V::null());
 }
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.check3, At(2177, 2194)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<V, Exit>(failure(({ let mut text = String::new(); text.push_str("dependency inventory field "); text.push_str(s1); text.push_str(" is malformed"); V::string(text) }).borrow().text()));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
return Ok::<V, Exit>(s4);
}

pub fn xsh_field(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<V, Exit> {
return Ok(match s0.text_entry(s1) { Some(value) => value.to_owned(), None => V::null() });
}

pub fn xsh_text(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<V, Exit> {
let mut s3 = match { let value = { let a0 = s0; let a1 = s1; xsh_field(rt, image, a0, a1) }?; rt.require(value, &image.check4, At(1910, 1940)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<V, Exit>(failure(({ let mut text = String::new(); text.push_str("dependency inventory field "); text.push_str(s1); text.push_str(" is malformed"); V::string(text) }).borrow().text()));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
return Ok::<V, Exit>(s3);
}

pub fn xsh_choice(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str, s2: R<'_>) -> Result<V, Exit> {
let mut s4 = match { let a0 = s0; let a1 = s1; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(2771, 2787))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(2771, 2788))) };
if !rt.member(s4.borrow(), s2, At(2826, 2845))? { return Err::<V, Exit>(failure(({ let mut text = String::new(); text.push_str("invalid "); text.push_str(s1); text.push_str(": "); text.push_str(s4.text()); V::string(text) }).borrow().text()));
 }
return Ok::<V, Exit>(s4);
}

pub fn xsh_object(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = match { let value = s0.to_owned(); rt.require(value, &image.check5, At(1731, 1752)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<V, Exit>(failure("dependency inventory record is not an object"));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
return Ok::<V, Exit>(s2);
}

pub fn xsh_items(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
if s0.is_null() { return Ok::<V, Exit>(V::empty_list());
 }
let mut s2 = match { let value = s0.to_owned(); rt.require(value, &image.check6, At(2578, 2602)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<V, Exit>(failure("dependency inventory record is not a list"));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
return Ok::<V, Exit>(s2);
}

pub fn xsh_edge(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<Rec5, Exit> {
let mut s2 = match { let a0 = s0; xsh_object(rt, image, a0).map_err(|exit| rt.left(exit, "object", At(4274, 4287))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(4274, 4288))) };
return Ok::<Rec5, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "from"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(4309, 4327))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(4309, 4328))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "to"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(4341, 4357))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(4341, 4358))) }; let f2 = match { let a0 = s2.borrow(); let a1 = "relation"; let a2 = image.constant1.borrow(); xsh_choice(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "choice", At(4374, 4424))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(4374, 4425))) }; let f3 = match { let a0 = s2.borrow(); let a1 = "scope"; let a2 = image.constant2.borrow(); xsh_choice(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "choice", At(4438, 4590))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(4438, 4591))) }; let f4 = match { let a0 = s2.borrow(); let a1 = "optional"; xsh_boolean(rt, image, a0, a1).map_err(|exit| rt.left(exit, "boolean", At(4607, 4632))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(4607, 4633))) }; let f5 = match { let a0 = s2.borrow(); let a1 = "constraint"; xsh_optional_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "optional_text", At(4651, 4684))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(4651, 4685))) }; let f6 = match { let a0 = s2.borrow(); let a1 = "resolved_version"; xsh_optional_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "optional_text", At(4709, 4748))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(4709, 4749))) }; let f7 = match { let a0 = s2.borrow(); let a1 = "condition"; xsh_optional_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "optional_text", At(4766, 4798))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(4766, 4799))) }; let f8 = match { let a0 = s2.borrow(); let a1 = "source_kind"; let a2 = image.constant3.borrow(); xsh_choice(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "choice", At(4818, 4854))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(4818, 4855))) }; let f9 = match { let a0 = s2.borrow(); let a1 = "resolution"; let a2 = image.constant4.borrow(); xsh_choice(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "choice", At(4873, 4971))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(4873, 4972))) }; let f10 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "evidence"; xsh_field(rt, image, a0, a1) }?; xsh_items(rt, image, a0.borrow()).map_err(|exit| rt.left(exit, "items", At(5017, 5047))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(5017, 5048))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(5005, 5048))?; position += 1; let mut s3 = value; let item = match { let a0 = s3; xsh_evidence(rt, image, a0).map_err(|exit| rt.left(exit, "evidence", At(4989, 5003))) }.map(|v| v.into_v(image)) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(4989, 5004))) }; items.push(item); } } V::list(items) }; Rec5 { f0: f7, f1: f5, f2: f10, f3: f0, f4: f4, f5: f2, f6: f9, f7: f6, f8: f3, f9: f8, f10: f1 } });
}

pub fn xsh_evidence(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<Rec7, Exit> {
let mut s2 = match { let a0 = s0; xsh_object(rt, image, a0).map_err(|exit| rt.left(exit, "object", At(4129, 4142))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(4129, 4143))) };
return Ok::<Rec7, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "path"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(4156, 4174))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(4156, 4175))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "locator"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(4186, 4207))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(4186, 4208))) }; Rec7 { f0: f1, f1: f0 } });
}

pub fn xsh_boolean(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<bool, Exit> {
let mut s3 = match { let value = { let a0 = s0; let a1 = s1; xsh_field(rt, image, a0, a1) }?; rt.require(value, &image.check7, At(2358, 2389)) }.map(|value| value.borrow().bool()) { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<bool, Exit>(failure(({ let mut text = String::new(); text.push_str("dependency inventory field "); text.push_str(s1); text.push_str(" is malformed"); V::string(text) }).borrow().text()));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
return Ok::<bool, Exit>(s3);
}

pub fn xsh_instance(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<Rec4, Exit> {
let mut s2 = match { let a0 = s0; xsh_object(rt, image, a0).map_err(|exit| rt.left(exit, "object", At(3539, 3552))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3539, 3553))) };
return Ok::<Rec4, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "id"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(3569, 3585))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3569, 3586))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "purl"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(3598, 3616))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3598, 3617))) }; let f2 = match { let a0 = s2.borrow(); let a1 = "component"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(3634, 3657))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3634, 3658))) }; let f3 = match { let a0 = s2.borrow(); let a1 = "version"; xsh_optional_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "optional_text", At(3673, 3703))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3673, 3704))) }; let f4 = match { let a0 = s2.borrow(); let a1 = "source_kind"; let a2 = image.constant3.borrow(); xsh_choice(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "choice", At(3723, 3759))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3723, 3760))) }; let f5 = match { let a0 = s2.borrow(); let a1 = "context"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(3775, 3796))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3775, 3797))) }; let f6 = match { let a0 = s2.borrow(); let a1 = "registry_url"; xsh_optional_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "optional_text", At(3817, 3852))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3817, 3853))) }; let f7 = match { let a0 = s2.borrow(); let a1 = "repository_url"; xsh_optional_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "optional_text", At(3875, 3912))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3875, 3913))) }; let f8 = match { let a0 = s2.borrow(); let a1 = "vcs_url"; xsh_optional_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "optional_text", At(3928, 3958))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3928, 3959))) }; let f9 = match { let a0 = s2.borrow(); let a1 = "commit"; xsh_optional_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "optional_text", At(3973, 4002))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3973, 4003))) }; let f10 = match { let a0 = s2.borrow(); let a1 = "first_party"; xsh_boolean(rt, image, a0, a1).map_err(|exit| rt.left(exit, "boolean", At(4022, 4050))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(4022, 4051))) }; Rec4 { f0: f9, f1: f2, f2: f5, f3: f10, f4: f0, f5: f1, f6: f6, f7: f7, f8: f4, f9: f8, f10: f3 } });
}

pub fn xsh_component(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<Rec3, Exit> {
let mut s2 = match { let a0 = s0; xsh_object(rt, image, a0).map_err(|exit| rt.left(exit, "object", At(3277, 3290))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3277, 3291))) };
return Ok::<Rec3, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "purl"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(3309, 3327))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3309, 3328))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "ecosystem"; let a2 = image.constant5.borrow(); xsh_choice(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "choice", At(3345, 3382))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3345, 3383))) }; let f2 = match { let a0 = s2.borrow(); let a1 = "name"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(3395, 3413))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3395, 3414))) }; let f3 = match { let a0 = s2.borrow(); let a1 = "display_name"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(3434, 3460))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3434, 3461))) }; Rec3 { f0: f3, f1: f1, f2: f2, f3: f0 } });
}

pub fn xsh_project(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<Rec2, Exit> {
let mut s2 = match { let a0 = s0; xsh_object(rt, image, a0).map_err(|exit| rt.left(exit, "object", At(3071, 3084))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3071, 3085))) };
return Ok::<Rec2, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "id"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(3096, 3112))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3096, 3113))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "ecosystem"; let a2 = image.constant5.borrow(); xsh_choice(rt, image, a0, a1, a2).map_err(|exit| rt.left(exit, "choice", At(3126, 3163))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3126, 3164))) }; let f2 = match { let a0 = s2.borrow(); let a1 = "directory"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(3177, 3200))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(3177, 3201))) }; Rec2 { f0: f2, f1: f1, f2: f0 } });
}

pub fn xsh_input(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<Rec1, Exit> {
let mut s2 = match { let a0 = s0; xsh_object(rt, image, a0).map_err(|exit| rt.left(exit, "object", At(2926, 2939))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(2926, 2940))) };
return Ok::<Rec1, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "path"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(2953, 2971))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(2953, 2972))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "blob"; xsh_text(rt, image, a0, a1).map_err(|exit| rt.left(exit, "text", At(2980, 2998))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(2980, 2999))) }; Rec1 { f0: f1, f1: f0 } });
}
