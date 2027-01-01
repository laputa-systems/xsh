use xsh::native_lex::{
    At, Boundary, BoundaryReturn, CallSite, Exit, Flow, Native, R, Requirement, Runtime, RuntimeOp, Shape, V, byte_at, count_chars, error_value, failure, find,
    ord, parse_int, present, raise, raise_value, same, text_in, unwrap,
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
    constants: Vec<V>,
    checks: Vec<Requirement>,
}

impl Image {
    pub fn new(rt: &Runtime<'_>) -> Result<Self, String> {
        let shape0 = rt.shape(["blob", "path"]);
        let shape1 = rt.shape(["directory", "ecosystem", "id"]);
        let shape2 = rt.shape(["display_name", "ecosystem", "name", "purl"]);
        let shape3 = rt.shape(["commit", "component", "context", "first_party", "id", "purl", "registry_url", "repository_url", "source_kind", "vcs_url", "version"]);
        let shape4 = rt.shape(["locator", "path"]);
        let shape5 = rt.shape(["condition", "constraint", "evidence", "from_id", "optional", "relation", "resolution", "resolved_version", "scope", "source_kind", "to_id"]);
        let shape6 = rt.shape(["kind", "locator", "message", "path"]);
        let shape7 = rt.shape(["components", "edges", "inputs", "inputs_fingerprint", "instances", "issues", "projects", "repository", "schema", "tags"]);
        let mut constants = Vec::with_capacity(6);
        constants.push(V::list(vec![V::str("cargo"), V::str("pypi"), V::str("npm"), V::str("golang"), V::str("swift"), V::str("github"), V::str("docker"), V::str("apk"), V::str("generic"), V::str("local"), V::str("toolchain"), V::str("system"), V::str("service"), V::str("artifact"), V::str("git"), V::str("command")]));
        constants.push(V::list(vec![V::str("registry"), V::str("git"), V::str("path"), V::str("workspace"), V::str("url"), V::str("vendored"), V::str("image")]));
        constants.push(V::list(vec![V::str("direct"), V::str("transitive")]));
        constants.push(V::list(vec![V::str("runtime"), V::str("dev"), V::str("build"), V::str("test"), V::str("optional"), V::str("peer"), V::str("ci"), V::str("toolchain"), V::str("image"), V::str("system"), V::str("service")]));
        constants.push(V::list(vec![V::str("resolved"), V::str("conditional"), V::str("declared_only"), V::str("unknown"), V::str("unsupported")]));
        constants.push(V::list(vec![V::str("checkout_missing"), V::str("origin_mismatch"), V::str("default_ref_missing"), V::str("git_failure"), V::str("parse_error"), V::str("lock_mismatch"), V::str("missing_lock"), V::str("unsupported_format"), V::str("dynamic_value"), V::str("symlink_skipped"), V::str("submodule"), V::str("vendored_unknown"), V::str("non_utf8")]));
        let mut checks = Vec::with_capacity(8);
        checks.push(rt.requirement(1, 7)?);
        checks.push(rt.requirement(2, 19)?);
        checks.push(rt.requirement(3, 39)?);
        checks.push(rt.requirement(4, 52)?);
        checks.push(rt.requirement(5, 68)?);
        checks.push(rt.requirement(14, 324)?);
        checks.push(rt.requirement(14, 333)?);
        checks.push(rt.requirement(14, 342)?);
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

fn xsh_0_field(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(0);
return Ok(match s0.text_entry(s1) { Some(value) => value.to_owned(), None => V::null() });
}

fn xsh_1_object(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(1);
let mut s2 = match { let value = s0.to_owned(); rt.require(value, &image.checks[0], At(0, 1731, 1752)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Err::<V, Exit>(failure("dependency inventory record is not an object"));
 unreachable!("a guard body that ends") } } };
return Ok::<V, Exit>(s2);
}

fn xsh_2_text(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(2);
let mut s3 = match { let value = { let a0 = s0; let a1 = s1; rt.enter_call(0); let result = xsh_0_field(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 0, At(0, 1910, 1927))) }?; rt.require(value, &image.checks[1], At(0, 1910, 1940)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Err::<V, Exit>(failure(({ let mut text = String::new(); text.push_str("dependency inventory field "); text.push_str(s1); text.push_str(" is malformed"); V::string(text) }).borrow().text()));
 unreachable!("a guard body that ends") } } };
return Ok::<V, Exit>(s3);
}

fn xsh_3_optional_text(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(3);
let mut s3 = { let a0 = s0; let a1 = s1; rt.enter_call(0); let result = xsh_0_field(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 0, At(0, 2102, 2119))) }?;
if s3.borrow().is_null() { return Ok::<V, Exit>(V::null());
 }
let mut s4 = match { let value = s3.clone(); rt.require(value, &image.checks[2], At(0, 2177, 2194)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Err::<V, Exit>(failure(({ let mut text = String::new(); text.push_str("dependency inventory field "); text.push_str(s1); text.push_str(" is malformed"); V::string(text) }).borrow().text()));
 unreachable!("a guard body that ends") } } };
return Ok::<V, Exit>(s4);
}

fn xsh_4_boolean(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str) -> Result<bool, Exit> {
let _profile_frame = rt.profile_frame(4);
let mut s3 = match { let value = { let a0 = s0; let a1 = s1; rt.enter_call(0); let result = xsh_0_field(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 0, At(0, 2358, 2375))) }?; rt.require(value, &image.checks[3], At(0, 2358, 2389)) }.map(|value| value.borrow().bool()) { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Err::<bool, Exit>(failure(({ let mut text = String::new(); text.push_str("dependency inventory field "); text.push_str(s1); text.push_str(" is malformed"); V::string(text) }).borrow().text()));
 unreachable!("a guard body that ends") } } };
return Ok::<bool, Exit>(s3);
}

fn xsh_5_items(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(5);
if s0.is_null() { return Ok::<V, Exit>(V::empty_list());
 }
let mut s2 = match { let value = s0.to_owned(); rt.require(value, &image.checks[4], At(0, 2578, 2602)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Err::<V, Exit>(failure("dependency inventory record is not a list"));
 unreachable!("a guard body that ends") } } };
return Ok::<V, Exit>(s2);
}

fn xsh_6_choice(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>, s1: &str, s2: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(6);
let mut s4 = match { let a0 = s0; let a1 = s1; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 2771, 2787))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2771, 2788))) };
if !rt.member(s4.borrow(), s2, At(0, 2826, 2845))? { return Err::<V, Exit>(failure(({ let mut text = String::new(); text.push_str("invalid "); text.push_str(s1); text.push_str(": "); text.push_str(s4.text()); V::string(text) }).borrow().text()));
 }
return Ok::<V, Exit>(s4);
}

fn xsh_7_input(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(7);
let mut s2 = match { let a0 = s0; rt.enter_call(1); let result = xsh_1_object(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 2926, 2939))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2926, 2940))) };
return Ok::<V, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "path"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 2953, 2971))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2953, 2972))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "blob"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 2980, 2998))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 2980, 2999))) }; image.shape0.record([f1, f0]) });
}

fn xsh_8_project(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(8);
let mut s2 = match { let a0 = s0; rt.enter_call(1); let result = xsh_1_object(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 3071, 3084))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3071, 3085))) };
return Ok::<V, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "id"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 3096, 3112))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3096, 3113))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "ecosystem"; let a2 = image.constants[0].borrow(); rt.enter_call(6); let result = xsh_6_choice(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 6, At(0, 3126, 3163))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3126, 3164))) }; let f2 = match { let a0 = s2.borrow(); let a1 = "directory"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 3177, 3200))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3177, 3201))) }; image.shape1.record([f2, f1, f0]) });
}

fn xsh_9_component(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(9);
let mut s2 = match { let a0 = s0; rt.enter_call(1); let result = xsh_1_object(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 3277, 3290))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3277, 3291))) };
return Ok::<V, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "purl"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 3309, 3327))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3309, 3328))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "ecosystem"; let a2 = image.constants[0].borrow(); rt.enter_call(6); let result = xsh_6_choice(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 6, At(0, 3345, 3382))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3345, 3383))) }; let f2 = match { let a0 = s2.borrow(); let a1 = "name"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 3395, 3413))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3395, 3414))) }; let f3 = match { let a0 = s2.borrow(); let a1 = "display_name"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 3434, 3460))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3434, 3461))) }; image.shape2.record([f3, f1, f2, f0]) });
}

fn xsh_10_instance(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(10);
let mut s2 = match { let a0 = s0; rt.enter_call(1); let result = xsh_1_object(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 3539, 3552))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3539, 3553))) };
return Ok::<V, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "id"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 3569, 3585))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3569, 3586))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "purl"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 3598, 3616))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3598, 3617))) }; let f2 = match { let a0 = s2.borrow(); let a1 = "component"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 3634, 3657))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3634, 3658))) }; let f3 = match { let a0 = s2.borrow(); let a1 = "version"; rt.enter_call(3); let result = xsh_3_optional_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 3, At(0, 3673, 3703))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3673, 3704))) }; let f4 = match { let a0 = s2.borrow(); let a1 = "source_kind"; let a2 = image.constants[1].borrow(); rt.enter_call(6); let result = xsh_6_choice(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 6, At(0, 3723, 3759))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3723, 3760))) }; let f5 = match { let a0 = s2.borrow(); let a1 = "context"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 3775, 3796))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3775, 3797))) }; let f6 = match { let a0 = s2.borrow(); let a1 = "registry_url"; rt.enter_call(3); let result = xsh_3_optional_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 3, At(0, 3817, 3852))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3817, 3853))) }; let f7 = match { let a0 = s2.borrow(); let a1 = "repository_url"; rt.enter_call(3); let result = xsh_3_optional_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 3, At(0, 3875, 3912))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3875, 3913))) }; let f8 = match { let a0 = s2.borrow(); let a1 = "vcs_url"; rt.enter_call(3); let result = xsh_3_optional_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 3, At(0, 3928, 3958))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3928, 3959))) }; let f9 = match { let a0 = s2.borrow(); let a1 = "commit"; rt.enter_call(3); let result = xsh_3_optional_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 3, At(0, 3973, 4002))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 3973, 4003))) }; let f10 = match { let a0 = s2.borrow(); let a1 = "first_party"; rt.enter_call(4); let result = xsh_4_boolean(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 4, At(0, 4022, 4050))) }.map(V::bool) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4022, 4051))) }; image.shape3.record([f9, f2, f5, f10, f0, f1, f6, f7, f4, f8, f3]) });
}

fn xsh_11_evidence(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(11);
let mut s2 = match { let a0 = s0; rt.enter_call(1); let result = xsh_1_object(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 4129, 4142))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4129, 4143))) };
return Ok::<V, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "path"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 4156, 4174))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4156, 4175))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "locator"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 4186, 4207))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4186, 4208))) }; image.shape4.record([f1, f0]) });
}

fn xsh_12_edge(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(12);
let mut s2 = match { let a0 = s0; rt.enter_call(1); let result = xsh_1_object(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 4274, 4287))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4274, 4288))) };
return Ok::<V, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "from"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 4309, 4327))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4309, 4328))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "to"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 4341, 4357))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4341, 4358))) }; let f2 = match { let a0 = s2.borrow(); let a1 = "relation"; let a2 = image.constants[2].borrow(); rt.enter_call(6); let result = xsh_6_choice(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 6, At(0, 4374, 4424))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4374, 4425))) }; let f3 = match { let a0 = s2.borrow(); let a1 = "scope"; let a2 = image.constants[3].borrow(); rt.enter_call(6); let result = xsh_6_choice(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 6, At(0, 4438, 4590))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4438, 4591))) }; let f4 = match { let a0 = s2.borrow(); let a1 = "optional"; rt.enter_call(4); let result = xsh_4_boolean(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 4, At(0, 4607, 4632))) }.map(V::bool) { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4607, 4633))) }; let f5 = match { let a0 = s2.borrow(); let a1 = "constraint"; rt.enter_call(3); let result = xsh_3_optional_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 3, At(0, 4651, 4684))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4651, 4685))) }; let f6 = match { let a0 = s2.borrow(); let a1 = "resolved_version"; rt.enter_call(3); let result = xsh_3_optional_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 3, At(0, 4709, 4748))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4709, 4749))) }; let f7 = match { let a0 = s2.borrow(); let a1 = "condition"; rt.enter_call(3); let result = xsh_3_optional_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 3, At(0, 4766, 4798))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4766, 4799))) }; let f8 = match { let a0 = s2.borrow(); let a1 = "source_kind"; let a2 = image.constants[1].borrow(); rt.enter_call(6); let result = xsh_6_choice(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 6, At(0, 4818, 4854))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4818, 4855))) }; let f9 = match { let a0 = s2.borrow(); let a1 = "resolution"; let a2 = image.constants[4].borrow(); rt.enter_call(6); let result = xsh_6_choice(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 6, At(0, 4873, 4971))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4873, 4972))) }; let f10 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "evidence"; rt.enter_call(0); let result = xsh_0_field(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 0, At(0, 5023, 5046))) }?; rt.enter_call(5); let result = xsh_5_items(rt, image, a0.borrow()); result.map_err(|exit| rt.left(exit, 5, At(0, 5017, 5047))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5017, 5048))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 5005, 5048))?; position += 1; let mut s3 = value; let item = match { let a0 = s3; rt.enter_call(11); let result = xsh_11_evidence(rt, image, a0); result.map_err(|exit| rt.left(exit, 11, At(0, 4989, 5003))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 4989, 5004))) }; items.push(item); } } V::list(items) }; image.shape5.record([f7, f5, f10, f0, f4, f2, f9, f6, f3, f8, f1]) });
}

fn xsh_13_issue(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(13);
let mut s2 = match { let a0 = s0; rt.enter_call(1); let result = xsh_1_object(rt, image, a0); result.map_err(|exit| rt.left(exit, 1, At(0, 5121, 5134))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5121, 5135))) };
return Ok::<V, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "kind"; let a2 = image.constants[5].borrow(); rt.enter_call(6); let result = xsh_6_choice(rt, image, a0, a1, a2); result.map_err(|exit| rt.left(exit, 6, At(0, 5153, 5180))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5153, 5181))) }; let f1 = match { let a0 = s2.borrow(); let a1 = "message"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 5196, 5217))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5196, 5218))) }; let f2 = match { let a0 = s2.borrow(); let a1 = "path"; rt.enter_call(3); let result = xsh_3_optional_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 3, At(0, 5230, 5257))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5230, 5258))) }; let f3 = match { let a0 = s2.borrow(); let a1 = "locator"; rt.enter_call(3); let result = xsh_3_optional_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 3, At(0, 5273, 5303))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5273, 5304))) }; image.shape6.record([f0, f3, f1, f2]) });
}

fn xsh_14_parse_repository(rt: &mut Runtime<'_>, image: &Image, s0: R<'_>) -> Result<V, Exit> {
let _profile_frame = rt.profile_frame(14);
let mut s2 = match { let value = s0.to_owned(); rt.require(value, &image.checks[5], At(0, 5405, 5429)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Err::<V, Exit>(failure("dependency inventory file is malformed"));
 unreachable!("a guard body that ends") } } };
let mut s3 = match { let value = { let a0 = s2.borrow(); let a1 = "tags"; rt.enter_call(0); let result = xsh_0_field(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 0, At(0, 5504, 5523))) }?; rt.require(value, &image.checks[6], At(0, 5504, 5542)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Err::<V, Exit>(failure("dependency inventory repository file is malformed"));
 unreachable!("a guard body that ends") } } };
let mut s4 = match { let value = { let a0 = s2.borrow(); let a1 = "inputs"; rt.enter_call(0); let result = xsh_0_field(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 0, At(0, 5636, 5657))) }?; rt.require(value, &image.checks[7], At(0, 5636, 5676)) } { Ok(value) => value, Err(exit) => { rt.caught(exit)?; { return Err::<V, Exit>(failure("dependency inventory repository file is malformed"));
 unreachable!("a guard body that ends") } } };
let mut s5 = match { let a0 = s2.borrow(); let a1 = "inputs_fingerprint"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 5769, 5801))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5769, 5802))) };
return Ok::<V, Exit>({ let f0 = match { let a0 = s2.borrow(); let a1 = "repository"; rt.enter_call(2); let result = xsh_2_text(rt, image, a0, a1); result.map_err(|exit| rt.left(exit, 2, At(0, 5826, 5850))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5826, 5851))) }; let f1 = s3; let f2 = { let mut items = Vec::new(); { let list = s4.borrow(); let mut position = 0; while let Some(value) = list.get(position) { rt.poll(At(0, 5889, 5907))?; position += 1; let mut s6 = value; let item = match { let a0 = s6; rt.enter_call(7); let result = xsh_7_input(rt, image, a0); result.map_err(|exit| rt.left(exit, 7, At(0, 5876, 5887))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5876, 5888))) }; items.push(item); } } V::list(items) }; let f3 = s5; let f4 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "projects"; rt.enter_call(0); let result = xsh_0_field(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 0, At(0, 5995, 6018))) }?; rt.enter_call(5); let result = xsh_5_items(rt, image, a0.borrow()); result.map_err(|exit| rt.left(exit, 5, At(0, 5989, 6019))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5989, 6020))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 5977, 6020))?; position += 1; let mut s7 = value; let item = match { let a0 = s7; rt.enter_call(8); let result = xsh_8_project(rt, image, a0); result.map_err(|exit| rt.left(exit, 8, At(0, 5962, 5975))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 5962, 5976))) }; items.push(item); } } V::list(items) }; let f5 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "components"; rt.enter_call(0); let result = xsh_0_field(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 0, At(0, 6075, 6100))) }?; rt.enter_call(5); let result = xsh_5_items(rt, image, a0.borrow()); result.map_err(|exit| rt.left(exit, 5, At(0, 6069, 6101))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6069, 6102))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 6057, 6102))?; position += 1; let mut s8 = value; let item = match { let a0 = s8; rt.enter_call(9); let result = xsh_9_component(rt, image, a0); result.map_err(|exit| rt.left(exit, 9, At(0, 6040, 6055))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6040, 6056))) }; items.push(item); } } V::list(items) }; let f6 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "instances"; rt.enter_call(0); let result = xsh_0_field(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 0, At(0, 6155, 6179))) }?; rt.enter_call(5); let result = xsh_5_items(rt, image, a0.borrow()); result.map_err(|exit| rt.left(exit, 5, At(0, 6149, 6180))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6149, 6181))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 6137, 6181))?; position += 1; let mut s9 = value; let item = match { let a0 = s9; rt.enter_call(10); let result = xsh_10_instance(rt, image, a0); result.map_err(|exit| rt.left(exit, 10, At(0, 6121, 6135))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6121, 6136))) }; items.push(item); } } V::list(items) }; let f7 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "edges"; rt.enter_call(0); let result = xsh_0_field(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 0, At(0, 6226, 6246))) }?; rt.enter_call(5); let result = xsh_5_items(rt, image, a0.borrow()); result.map_err(|exit| rt.left(exit, 5, At(0, 6220, 6247))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6220, 6248))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 6208, 6248))?; position += 1; let mut s10 = value; let item = match { let a0 = s10; rt.enter_call(12); let result = xsh_12_edge(rt, image, a0); result.map_err(|exit| rt.left(exit, 12, At(0, 6196, 6206))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6196, 6207))) }; items.push(item); } } V::list(items) }; let f8 = { let mut items = Vec::new(); { let list = match { let a0 = { let a0 = s2.borrow(); let a1 = "issues"; rt.enter_call(0); let result = xsh_0_field(rt, image, a0, a1); result.map_err(|exit| rt.escaped(exit, 0, At(0, 6295, 6316))) }?; rt.enter_call(5); let result = xsh_5_items(rt, image, a0.borrow()); result.map_err(|exit| rt.left(exit, 5, At(0, 6289, 6317))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6289, 6318))) }; let mut position = 0; while let Some(value) = list.borrow().get(position) { rt.poll(At(0, 6277, 6318))?; position += 1; let mut s11 = value; let item = match { let a0 = s11; rt.enter_call(13); let result = xsh_13_issue(rt, image, a0); result.map_err(|exit| rt.left(exit, 13, At(0, 6264, 6275))) } { Ok(value) => value, Err(exit) => return Err(rt.propagated(exit, At(0, 6264, 6276))) }; items.push(item); } } V::list(items) }; let f9 = V::int((1_i64)); image.shape7.record([f5, f7, f2, f3, f6, f8, f4, f0, f9, f1]) });
}

pub const NATIVE: &[Native<Image>] = &[
    Native { index: 0, name: "field", depth: 1, fallible: false, run: |rt, image, args| xsh_0_field(rt, image, args.at(0), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 1, name: "object", depth: 1, fallible: true, run: |rt, image, args| xsh_1_object(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 2, name: "text", depth: 2, fallible: true, run: |rt, image, args| xsh_2_text(rt, image, args.at(0), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 3, name: "optional_text", depth: 2, fallible: true, run: |rt, image, args| xsh_3_optional_text(rt, image, args.at(0), args.at(1).text()), boundaries: &[], fallbacks: &[] },
    Native { index: 4, name: "boolean", depth: 2, fallible: true, run: |rt, image, args| xsh_4_boolean(rt, image, args.at(0), args.at(1).text()).map(V::bool), boundaries: &[], fallbacks: &[] },
    Native { index: 5, name: "items", depth: 1, fallible: true, run: |rt, image, args| xsh_5_items(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 6, name: "choice", depth: 3, fallible: true, run: |rt, image, args| xsh_6_choice(rt, image, args.at(0), args.at(1).text(), args.at(2)), boundaries: &[], fallbacks: &[] },
    Native { index: 7, name: "input", depth: 3, fallible: true, run: |rt, image, args| xsh_7_input(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 8, name: "project", depth: 4, fallible: true, run: |rt, image, args| xsh_8_project(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 9, name: "component", depth: 4, fallible: true, run: |rt, image, args| xsh_9_component(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 10, name: "instance", depth: 4, fallible: true, run: |rt, image, args| xsh_10_instance(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 11, name: "evidence", depth: 3, fallible: true, run: |rt, image, args| xsh_11_evidence(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 12, name: "edge", depth: 4, fallible: true, run: |rt, image, args| xsh_12_edge(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 13, name: "issue", depth: 4, fallible: true, run: |rt, image, args| xsh_13_issue(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
    Native { index: 14, name: "parse_repository", depth: 5, fallible: true, run: |rt, image, args| xsh_14_parse_repository(rt, image, args.at(0)), boundaries: &[], fallbacks: &[] },
];
