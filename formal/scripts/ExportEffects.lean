import Xsh.Effects.ApiClassification

/-!
Writes the Rust copy of the API-to-effect table, `src/syntax/effects/table.rs`,
from its Lean definition in `Xsh/Effects/ApiClassification.lean`. Run it
from the repository root after building `Xsh.Effects.ApiClassification`.
The Cargo test
`syntax::effects::tests::rust_effect_table_is_generated_from_the_lean_definition`
fails until the copy matches the definition.
-/

open Xsh.Semantics.Effects (EffectSet)
open Xsh.Semantics.Effects.Api

private def usage :=
  "Usage: lean --run formal/scripts/ExportEffects.lean [--check]\n" ++
  "Writes src/syntax/effects/table.rs from the Lean effect table.\n" ++
  "With --check, writes nothing and exits 1 when the file differs."

private def tablePath := "src/syntax/effects/table.rs"

private def rustString (text : String) : String :=
  "\"" ++ text ++ "\""

private def rustBool (b : Bool) : String := if b then "true" else "false"

private def capitalize (name : String) : String :=
  match name.toList with
  | [] => ""
  | c :: rest => String.ofList (c.toUpper :: rest)

private def effectText : Xsh.Syntax.Effect → String
  | .fs => "Effect::Fs" | .net => "Effect::Net" | .process => "Effect::Process"
  | .env => "Effect::Env" | .time => "Effect::Time" | .error => "Effect::Error" | .io => "Effect::Io"

private def effectsText (effects : EffectSet) : String :=
  "&[" ++ ", ".intercalate (effects.map effectText) ++ "]"

private def stringsText (names : List String) : String :=
  "&[" ++ ", ".intercalate (names.map rustString) ++ "]"

private def receiverName : MethodReceiver → String
  | .pathConstructor => "pathConstructor" | .result => "result" | .envPathList => "envPathList"
  | .path => "path" | .int => "int" | .float => "float" | .list => "list" | .map => "map"
  | .record => "record" | .stream => "stream" | .str => "str" | .bytes => "bytes"
  | .status => "status" | .digest => "digest" | .fsTree => "fsTree" | .regex => "regex"
  | .processHandle => "processHandle" | .netJob => "netJob" | .fsRoot => "fsRoot" | .fsFile => "fsFile" | .sharedMap => "sharedMap"
  | .nonEmpty => "nonEmpty" | .relPath => "relPath" | .set => "set" | .sqliteDb => "sqliteDb"
  | .tcpListener => "tcpListener" | .tcpConnection => "tcpConnection"
  | .udpSocket => "udpSocket" | .httpStream => "httpStream" | .http2Connection => "http2Connection"

private def receiversText (receivers : List MethodReceiver) : String :=
  "&[" ++ ", ".intercalate (receivers.map fun r => "MethodReceiver::" ++ capitalize (receiverName r)) ++ "]"

private def functionsText : Functions → String
  | .any => "Functions::Any"
  | .named names => s!"Functions::Named({stringsText names})"

private def moduleRowText (row : ModuleCallRow) : String :=
  "    ModuleCallRow {\n" ++
  s!"        modules: {stringsText row.modules},\n" ++
  s!"        functions: {functionsText row.functions},\n" ++
  s!"        linux_only: {rustBool row.linuxOnly},\n" ++
  s!"        effects: {effectsText row.effects},\n" ++
  "    },\n"

private def methodRowText (row : MethodRow) : String :=
  "    MethodRow {\n" ++
  s!"        receivers: {receiversText row.receivers},\n" ++
  s!"        impure_only: {rustBool row.impureOnly},\n" ++
  s!"        effects: {effectsText row.effects},\n" ++
  "    },\n"

private def tableFile : String :=
  "//! The API-to-effect table, generated from\n" ++
  "//! `formal/Xsh/Effects/ApiClassification.lean` by\n" ++
  "//! `formal/scripts/ExportEffects.lean`. Do not edit: change the Lean\n" ++
  "//! definition and run the script.\n\n" ++
  "use super::{Functions, MethodRow, ModuleCallRow};\n" ++
  "use crate::syntax::node::Effect;\n" ++
  "use xsh_registry::signature::MethodReceiver;\n\n" ++
  "/// The module-call rows; the first row that applies wins (`moduleCallRows`).\n" ++
  s!"pub(super) const MODULE_CALL_ROWS: [ModuleCallRow; {moduleCallRows.length}] = [\n" ++
  String.join (moduleCallRows.map moduleRowText) ++ "];\n\n" ++
  "/// The method rows; the first row that applies wins (`methodRows`).\n" ++
  s!"pub(super) const METHOD_ROWS: [MethodRow; {methodRows.length}] = [\n" ++
  String.join (methodRows.map methodRowText) ++ "];\n"

def main (args : List String) : IO UInt32 := do
  let check ← match args with
    | [] => pure false
    | ["--check"] => pure true
    | _ => IO.eprintln usage; return 2
  let current ← (IO.FS.readFile tablePath).toBaseIO
  let same := match current with
    | .ok current => current == tableFile
    | .error _ => false
  if same then return 0
  if check then
    IO.println s!"stale: {tablePath}"
    return 1
  IO.FS.writeFile tablePath tableFile
  return 0
