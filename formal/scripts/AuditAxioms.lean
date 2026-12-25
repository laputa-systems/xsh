private def isAllowedAxiom (name : Lean.Name) : Bool :=
  name == `propext || name == `Quot.sound || name == `Classical.choice

private def isProjectDeclaration
    (env : Lean.Environment) (projectModules : Array Lean.Name) (name : Lean.Name) : Bool :=
  match env.getModuleIdxFor? name with
  | some index =>
      let moduleName := env.header.moduleNames[index.toNat]!
      projectModules.contains moduleName || moduleName == env.mainModule
  | none => true

open Lean

/-- Lean compiles `T.ctorIdx` to a read of the constructor tag, through an
unsafe definition `T.ctorIdx._impl` that it generates for each inductive type
with several constructors. True only for a definition that is exactly that
one: it implements `T.ctorIdx`, has its type, reads the tag of its last
argument, a `T`, and has no other compiled code, and the kernel evaluates
`T.ctorIdx` of each constructor to that constructor's index. -/
private def isConstructorTagRead (env : Environment) (name : Name) (info : ConstantInfo) :
    MetaM Bool := do
  let .str (.str inductiveName "ctorIdx") "_impl" := name | return false
  let index := Name.str inductiveName "ctorIdx"
  let some (.inductInfo family) := env.find? inductiveName | return false
  let some indexInfo := env.find? index | return false
  let .defnInfo implementation := info | return false
  unless family.numCtors != 1 do return false
  unless Compiler.getImplementedBy? env index == some name do return false
  unless (Compiler.getImplementedBy? env name).isNone && !isExtern env name do return false
  unless !indexInfo.isUnsafe && implementation.type == indexInfo.type do return false
  let read ← Meta.forallTelescope implementation.type fun arguments _ => do
    let some value := arguments.back? | return none
    let type ← Meta.inferType value
    unless type.getAppFn.isConstOf inductiveName do return none
    some <$> Meta.mkLambdaFVars arguments
      (mkApp2 (.const ``getObjTagNat [← Meta.getLevel type]) type value)
  unless read == some implementation.value do return false
  family.ctors.allM fun constructorName => do
    let constructor ← getConstInfoCtor constructorName
    let levels := constructor.levelParams.map mkLevelParam
    Meta.forallTelescope constructor.type fun arguments type => do
      let value := mkAppN (.const constructorName levels) arguments
      let found := mkApp (mkAppN (.const index levels) type.getAppArgs) value
      let agrees := Kernel.isDefEq env (← getLCtx) found (mkRawNatLit constructor.cidx)
      return agrees.toOption.getD false

run_cmd do
  let env ← getEnv
  for moduleName in xshAuditProjectModules do
    unless env.header.moduleNames.contains moduleName do
      throwError m!"project module was not imported: {moduleName}"

  let mut checkedDeclarations := 0
  for (name, info) in env.constants.toList do
    if isProjectDeclaration env xshAuditProjectModules name then
      checkedDeclarations := checkedDeclarations + 1
      if info.isUnsafe && !(← Elab.Command.liftTermElabM (isConstructorTagRead env name info)) then
        throwError m!"unsafe project declaration rejected: {name}"
      if info matches .axiomInfo _ then
        throwError m!"project axiom declaration rejected: {name}"
      let axioms ← collectAxioms name
      let forbidden := axioms.filter (fun axiomName => !isAllowedAxiom axiomName)
      if !forbidden.isEmpty then
        throwError m!"{name} depends on forbidden axioms {forbidden}"
  for root in xshClosedRoots do
    let some info := env.find? root
      | throwError m!"closed proof root is not a declaration: {root}"
    unless info matches .thmInfo _ do
      throwError m!"closed proof root is not a theorem: {root}"
    let some index := env.getModuleIdxFor? root
      | throwError m!"closed proof root is outside the project modules: {root}"
    unless xshAuditProjectModules.contains env.header.moduleNames[index.toNat]! do
      throwError m!"closed proof root is outside the project modules: {root}"
  if checkedDeclarations == 0 then
    throwError "no project declarations found"
  logInfo m!"Axiom allowlist passed for {checkedDeclarations} project declaration(s) and {xshClosedRoots.size} closed root(s)"
