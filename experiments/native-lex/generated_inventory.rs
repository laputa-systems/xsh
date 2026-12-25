use xsh::native_lex::{
    At, Case, Exit, R, Requirement, Runtime, Shape, V, failure, find, present, raise, settle, text_in, unwrap,
};

pub struct Image {
    shape0: Shape<10>,
    shape1: Shape<4>,
    shape2: Shape<11>,
    shape3: Shape<2>,
    shape4: Shape<11>,
    shape5: Shape<4>,
    shape6: Shape<3>,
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
            shape1: rt.shape(["kind", "locator", "message", "path"]),
            shape2: rt.shape(["condition", "constraint", "evidence", "from_id", "optional", "relation", "resolution", "resolved_version", "scope", "source_kind", "to_id"]),
            shape3: rt.shape(["locator", "path"]),
            shape4: rt.shape(["commit", "component", "context", "first_party", "id", "purl", "registry_url", "repository_url", "source_kind", "vcs_url", "version"]),
            shape5: rt.shape(["display_name", "ecosystem", "name", "purl"]),
            shape6: rt.shape(["directory", "ecosystem", "id"]),
            shape7: rt.shape(["blob", "path"]),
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

pub fn xsh_parse_repository(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = match { let value = s0.to_owned(); rt.require(value, &image.check0, At(5405, 5429)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<V, Exit>(failure("dependency inventory file is malformed"));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
let mut s3 = match { let value = { let a0 = s2.borrow(); let a1 = "tags"; xsh_field(rt, image, a0, a1) }?; rt.require(value, &image.check1, At(5504, 5542)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<V, Exit>(failure("dependency inventory repository file is malformed"));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
let mut s4 = match { let value = { let a0 = s2.borrow(); let a1 = "inputs"; xsh_field(rt, image, a0, a1) }?; rt.require(value, &image.check2, At(5636, 5676)) } { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<V, Exit>(failure("dependency inventory repository file is malformed"));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
let mut s5 = { let a0 = s2.borrow(); let a1 = "inputs_fingerprint"; xsh_text(rt, image, a0, a1) }?;
return Ok::<V, Exit>({ let f0 = { let a0 = s2.borrow(); let a1 = "repository"; xsh_text(rt, image, a0, a1) }?; let f1 = s3; let f2 = { let mut items = Vec::new(); { let list = s4.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(5889, 5907))?; position += 1; let mut s6 = value; let item = { let a0 = s6; xsh_input(rt, image, a0) }?; items.push(item); } } V::list(items) }; let f3 = s5; let f4 = { let mut items = Vec::new(); { let list = { let a0 = { let a0 = s2.borrow(); let a1 = "projects"; xsh_field(rt, image, a0, a1) }?; xsh_items(rt, image, a0.borrow()) }?; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(5977, 6020))?; position += 1; let mut s7 = value; let item = { let a0 = s7; xsh_project(rt, image, a0) }?; items.push(item); } } V::list(items) }; let f5 = { let mut items = Vec::new(); { let list = { let a0 = { let a0 = s2.borrow(); let a1 = "components"; xsh_field(rt, image, a0, a1) }?; xsh_items(rt, image, a0.borrow()) }?; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(6057, 6102))?; position += 1; let mut s8 = value; let item = { let a0 = s8; xsh_component(rt, image, a0) }?; items.push(item); } } V::list(items) }; let f6 = { let mut items = Vec::new(); { let list = { let a0 = { let a0 = s2.borrow(); let a1 = "instances"; xsh_field(rt, image, a0, a1) }?; xsh_items(rt, image, a0.borrow()) }?; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(6137, 6181))?; position += 1; let mut s9 = value; let item = { let a0 = s9; xsh_instance(rt, image, a0) }?; items.push(item); } } V::list(items) }; let f7 = { let mut items = Vec::new(); { let list = { let a0 = { let a0 = s2.borrow(); let a1 = "edges"; xsh_field(rt, image, a0, a1) }?; xsh_items(rt, image, a0.borrow()) }?; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(6208, 6248))?; position += 1; let mut s10 = value; let item = { let a0 = s10; xsh_edge(rt, image, a0) }?; items.push(item); } } V::list(items) }; let f8 = { let mut items = Vec::new(); { let list = { let a0 = { let a0 = s2.borrow(); let a1 = "issues"; xsh_field(rt, image, a0, a1) }?; xsh_items(rt, image, a0.borrow()) }?; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(6277, 6318))?; position += 1; let mut s11 = value; let item = { let a0 = s11; xsh_issue(rt, image, a0) }?; items.push(item); } } V::list(items) }; let f9 = V::int((1_i64)); image.shape0.record([f5, f7, f2, f3, f6, f8, f4, f0, f9, f1]) });
}

pub fn xsh_issue(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = { let a0 = s0; xsh_object(rt, image, a0) }?;
return Ok::<V, Exit>({ let f0 = { let a0 = s2.borrow(); let a1 = "kind"; let a2 = image.constant0.borrow(); xsh_choice(rt, image, a0, a1, a2) }?; let f1 = { let a0 = s2.borrow(); let a1 = "message"; xsh_text(rt, image, a0, a1) }?; let f2 = { let a0 = s2.borrow(); let a1 = "path"; xsh_optional_text(rt, image, a0, a1) }?; let f3 = { let a0 = s2.borrow(); let a1 = "locator"; xsh_optional_text(rt, image, a0, a1) }?; image.shape1.record([f0, f3, f1, f2]) });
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
let mut s4 = { let a0 = s0; let a1 = s1; xsh_text(rt, image, a0, a1) }?;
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

pub fn xsh_edge(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = { let a0 = s0; xsh_object(rt, image, a0) }?;
return Ok::<V, Exit>({ let f0 = { let a0 = s2.borrow(); let a1 = "from"; xsh_text(rt, image, a0, a1) }?; let f1 = { let a0 = s2.borrow(); let a1 = "to"; xsh_text(rt, image, a0, a1) }?; let f2 = { let a0 = s2.borrow(); let a1 = "relation"; let a2 = image.constant1.borrow(); xsh_choice(rt, image, a0, a1, a2) }?; let f3 = { let a0 = s2.borrow(); let a1 = "scope"; let a2 = image.constant2.borrow(); xsh_choice(rt, image, a0, a1, a2) }?; let f4 = { let a0 = s2.borrow(); let a1 = "optional"; xsh_boolean(rt, image, a0, a1) }.map(V::bool)?; let f5 = { let a0 = s2.borrow(); let a1 = "constraint"; xsh_optional_text(rt, image, a0, a1) }?; let f6 = { let a0 = s2.borrow(); let a1 = "resolved_version"; xsh_optional_text(rt, image, a0, a1) }?; let f7 = { let a0 = s2.borrow(); let a1 = "condition"; xsh_optional_text(rt, image, a0, a1) }?; let f8 = { let a0 = s2.borrow(); let a1 = "source_kind"; let a2 = image.constant3.borrow(); xsh_choice(rt, image, a0, a1, a2) }?; let f9 = { let a0 = s2.borrow(); let a1 = "resolution"; let a2 = image.constant4.borrow(); xsh_choice(rt, image, a0, a1, a2) }?; let f10 = { let mut items = Vec::new(); { let list = { let a0 = { let a0 = s2.borrow(); let a1 = "evidence"; xsh_field(rt, image, a0, a1) }?; xsh_items(rt, image, a0.borrow()) }?; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(5005, 5048))?; position += 1; let mut s3 = value; let item = { let a0 = s3; xsh_evidence(rt, image, a0) }?; items.push(item); } } V::list(items) }; image.shape2.record([f7, f5, f10, f0, f4, f2, f9, f6, f3, f8, f1]) });
}

pub fn xsh_evidence(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = { let a0 = s0; xsh_object(rt, image, a0) }?;
return Ok::<V, Exit>({ let f0 = { let a0 = s2.borrow(); let a1 = "path"; xsh_text(rt, image, a0, a1) }?; let f1 = { let a0 = s2.borrow(); let a1 = "locator"; xsh_text(rt, image, a0, a1) }?; image.shape3.record([f1, f0]) });
}

pub fn xsh_boolean(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<bool, Exit> {
let mut s3 = match { let value = { let a0 = s0; let a1 = s1; xsh_field(rt, image, a0, a1) }?; rt.require(value, &image.check7, At(2358, 2389)) }.map(|value| value.borrow().bool()) { Ok(value) => value, Err(Exit::Raised(_)) => { return Err::<bool, Exit>(failure(({ let mut text = String::new(); text.push_str("dependency inventory field "); text.push_str(s1); text.push_str(" is malformed"); V::string(text) }).borrow().text()));
 unreachable!("a guard body that ends") }, Err(fault) => return Err(fault) };
return Ok::<bool, Exit>(s3);
}

pub fn xsh_instance(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = { let a0 = s0; xsh_object(rt, image, a0) }?;
return Ok::<V, Exit>({ let f0 = { let a0 = s2.borrow(); let a1 = "id"; xsh_text(rt, image, a0, a1) }?; let f1 = { let a0 = s2.borrow(); let a1 = "purl"; xsh_text(rt, image, a0, a1) }?; let f2 = { let a0 = s2.borrow(); let a1 = "component"; xsh_text(rt, image, a0, a1) }?; let f3 = { let a0 = s2.borrow(); let a1 = "version"; xsh_optional_text(rt, image, a0, a1) }?; let f4 = { let a0 = s2.borrow(); let a1 = "source_kind"; let a2 = image.constant3.borrow(); xsh_choice(rt, image, a0, a1, a2) }?; let f5 = { let a0 = s2.borrow(); let a1 = "context"; xsh_text(rt, image, a0, a1) }?; let f6 = { let a0 = s2.borrow(); let a1 = "registry_url"; xsh_optional_text(rt, image, a0, a1) }?; let f7 = { let a0 = s2.borrow(); let a1 = "repository_url"; xsh_optional_text(rt, image, a0, a1) }?; let f8 = { let a0 = s2.borrow(); let a1 = "vcs_url"; xsh_optional_text(rt, image, a0, a1) }?; let f9 = { let a0 = s2.borrow(); let a1 = "commit"; xsh_optional_text(rt, image, a0, a1) }?; let f10 = { let a0 = s2.borrow(); let a1 = "first_party"; xsh_boolean(rt, image, a0, a1) }.map(V::bool)?; image.shape4.record([f9, f2, f5, f10, f0, f1, f6, f7, f4, f8, f3]) });
}

pub fn xsh_component(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = { let a0 = s0; xsh_object(rt, image, a0) }?;
return Ok::<V, Exit>({ let f0 = { let a0 = s2.borrow(); let a1 = "purl"; xsh_text(rt, image, a0, a1) }?; let f1 = { let a0 = s2.borrow(); let a1 = "ecosystem"; let a2 = image.constant5.borrow(); xsh_choice(rt, image, a0, a1, a2) }?; let f2 = { let a0 = s2.borrow(); let a1 = "name"; xsh_text(rt, image, a0, a1) }?; let f3 = { let a0 = s2.borrow(); let a1 = "display_name"; xsh_text(rt, image, a0, a1) }?; image.shape5.record([f3, f1, f2, f0]) });
}

pub fn xsh_project(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = { let a0 = s0; xsh_object(rt, image, a0) }?;
return Ok::<V, Exit>({ let f0 = { let a0 = s2.borrow(); let a1 = "id"; xsh_text(rt, image, a0, a1) }?; let f1 = { let a0 = s2.borrow(); let a1 = "ecosystem"; let a2 = image.constant5.borrow(); xsh_choice(rt, image, a0, a1, a2) }?; let f2 = { let a0 = s2.borrow(); let a1 = "directory"; xsh_text(rt, image, a0, a1) }?; image.shape6.record([f2, f1, f0]) });
}

pub fn xsh_input(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let mut s2 = { let a0 = s0; xsh_object(rt, image, a0) }?;
return Ok::<V, Exit>({ let f0 = { let a0 = s2.borrow(); let a1 = "path"; xsh_text(rt, image, a0, a1) }?; let f1 = { let a0 = s2.borrow(); let a1 = "blob"; xsh_text(rt, image, a0, a1) }?; image.shape7.record([f1, f0]) });
}
