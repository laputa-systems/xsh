const ecosystems = [
  "cargo",
  "pypi",
  "npm",
  "golang",
  "swift",
  "github",
  "docker",
  "apk",
  "generic",
  "local",
  "toolchain",
  "system",
  "service",
  "artifact",
  "git",
  "command",
]
const sources = ["registry", "git", "path", "workspace", "url", "vendored", "image"]
const kinds = [
  "checkout_missing",
  "origin_mismatch",
  "default_ref_missing",
  "git_failure",
  "parse_error",
  "lock_mismatch",
  "missing_lock",
  "unsupported_format",
  "dynamic_value",
  "symlink_skipped",
  "submodule",
  "vendored_unknown",
  "non_utf8",
]

type Object = Map[Str, Any]

type InputFile = {path: Str, blob: Str}

type Evidence = {path: Str, locator: Str}

type Project = {id: Str, ecosystem: Str, directory: Str}

type Component = {purl: Str, ecosystem: Str, name: Str, display_name: Str}

type Instance = {
  id: Str,
  purl: Str,
  component: Str,
  version: Str?,
  source_kind: Str,
  context: Str,
  registry_url: Str?,
  repository_url: Str?,
  vcs_url: Str?,
  commit: Str?,
  first_party: Bool,
}

type Edge = {
  from_id: Str,
  to_id: Str,
  relation: Str,
  scope: Str,
  optional: Bool,
  constraint: Str?,
  resolved_version: Str?,
  condition: Str?,
  source_kind: Str,
  resolution: Str,
  evidence: List[Evidence],
}

type Issue = {kind: Str, message: Str, path: Str?, locator: Str?}

type RepositoryData = {
  repository: Str,
  tags: List[Str],
  inputs: List[InputFile],
  inputs_fingerprint: Str,
  projects: List[Project],
  components: List[Component],
  instances: List[Instance],
  edges: List[Edge],
  issues: List[Issue],
  schema: Int,
}

pure field(data: Object, key: Str) -> Any { data.get(key) ?? null }

pure object(value: Any) -> Result[Object, Error] {
  guard let result = value.require(Object) else { fail "dependency inventory record is not an object" }
  Ok(result)
}

pure text(value: Object, key: Str) -> Result[Str, Error] {
  guard let result = field(value, key).require(Str) else { fail f"dependency inventory field {key} is malformed" }
  Ok(result)
}

pure optional_text(value: Object, key: Str) -> Result[Str?, Error] {
  let item = field(value, key)
  return Ok(null) when item == null
  guard let result = item.require(Str) else { fail f"dependency inventory field {key} is malformed" }
  Ok(result)
}

pure boolean(value: Object, key: Str) -> Result[Bool, Error] {
  guard let result = field(value, key).require(Bool) else { fail f"dependency inventory field {key} is malformed" }
  Ok(result)
}

pure items(value: Any) -> Result[List[Any], Error] {
  return Ok([]) when value == null
  guard let result = value.require(List[Any]) else { fail "dependency inventory record is not a list" }
  Ok(result)
}

pure choice(value: Object, key: Str, allowed: List[Str]) -> Result[Str, Error] {
  let item = text(value, key)?
  fail f"invalid {key}: {item}" when item not in allowed
  Ok(item)
}

pure input(value: Any) -> Result[InputFile, Error] {
  let data = object(value)?
  Ok({path: text(data, "path")?, blob: text(data, "blob")?})
}

pure project(value: Any) -> Result[Project, Error] {
  let data = object(value)?
  Ok({id: text(data, "id")?, ecosystem: choice(data, "ecosystem", ecosystems)?, directory: text(data, "directory")?})
}

pure component(value: Any) -> Result[Component, Error] {
  let data = object(value)?
  Ok({
    purl: text(data, "purl")?,
    ecosystem: choice(data, "ecosystem", ecosystems)?,
    name: text(data, "name")?,
    display_name: text(data, "display_name")?,
  })
}

pure instance(value: Any) -> Result[Instance, Error] {
  let data = object(value)?
  Ok({
    id: text(data, "id")?,
    purl: text(data, "purl")?,
    component: text(data, "component")?,
    version: optional_text(data, "version")?,
    source_kind: choice(data, "source_kind", sources)?,
    context: text(data, "context")?,
    registry_url: optional_text(data, "registry_url")?,
    repository_url: optional_text(data, "repository_url")?,
    vcs_url: optional_text(data, "vcs_url")?,
    commit: optional_text(data, "commit")?,
    first_party: boolean(data, "first_party")?,
  })
}

pure evidence(value: Any) -> Result[Evidence, Error] {
  let data = object(value)?
  Ok({path: text(data, "path")?, locator: text(data, "locator")?})
}

pure edge(value: Any) -> Result[Edge, Error] {
  let data = object(value)?
  Ok({
    from_id: text(data, "from")?,
    to_id: text(data, "to")?,
    relation: choice(data, "relation", ["direct", "transitive"])?,
    scope: choice(
      data,
      "scope",
      ["runtime", "dev", "build", "test", "optional", "peer", "ci", "toolchain", "image", "system", "service"],
    )?,
    optional: boolean(data, "optional")?,
    constraint: optional_text(data, "constraint")?,
    resolved_version: optional_text(data, "resolved_version")?,
    condition: optional_text(data, "condition")?,
    source_kind: choice(data, "source_kind", sources)?,
    resolution: choice(data, "resolution", ["resolved", "conditional", "declared_only", "unknown", "unsupported"])?,
    evidence: [evidence(item)? for item in items(field(data, "evidence"))?],
  })
}

pure issue(value: Any) -> Result[Issue, Error] {
  let data = object(value)?
  Ok({
    kind: choice(data, "kind", kinds)?,
    message: text(data, "message")?,
    path: optional_text(data, "path")?,
    locator: optional_text(data, "locator")?,
  })
}

pure parse_repository(document: Any) -> Result[RepositoryData, Error] {
  guard let data = document.require(Object) else { fail "dependency inventory file is malformed" }
  guard let tags = field(data, "tags").require(List[Str]) else {
    fail "dependency inventory repository file is malformed"
  }
  guard let inputs = field(data, "inputs").require(List[Any]) else {
    fail "dependency inventory repository file is malformed"
  }
  let fingerprint = text(data, "inputs_fingerprint")?
  Ok({
    repository: text(data, "repository")?,
    tags,
    inputs: [input(item)? for item in inputs],
    inputs_fingerprint: fingerprint,
    projects: [project(item)? for item in items(field(data, "projects"))?],
    components: [component(item)? for item in items(field(data, "components"))?],
    instances: [instance(item)? for item in items(field(data, "instances"))?],
    edges: [edge(item)? for item in items(field(data, "edges"))?],
    issues: [issue(item)? for item in items(field(data, "issues"))?],
    schema: 1,
  })
}

proc main(...files: List[Str]) [fs, io, error] {
  for file in files {
    let data = parse_repository(json.read(fp"{file}")?)?
    print f"{data.repository}: {data.components.len()} components, {data.instances.len()} instances, {data.edges.len()} edges, {data.issues.len()} issues"
  }
}

test test_an_empty_inventory_is_read {
  let data = parse_repository({repository: "a", tags: [], inputs: [], inputs_fingerprint: "b"})?
  assert data.repository == "a"
  assert data.edges == []
}
