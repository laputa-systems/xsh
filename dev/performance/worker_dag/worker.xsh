use lib.closure

type Task = {name: Str, deps: List[Str], input: Str?}
type Input = {values: List[Int], receipt: Str}
type Receipt = {task: Str, version: Str, output: Str, input: Str, deps: Map[Str]}

proc arrive(directory: Path, task: Str, count: Int) {
  fp"{directory}/{task}".write("")
  for _ in range(3000) {
    return when (fs.children(directory)? |> count()) >= count
    time.sleep(10ms)
  }
  fail f"barrier: {count} workers never arrived"
}

proc values_of(text: Str) -> List[Int] {
  let lines = text.trim().split("\n")
  [line as Int for line in lines[1..]]
}

proc dependency(root: Path, dep: Str) -> Result[Input] {
  let receipt_path = fp"{root}/receipts/{dep}.json"
  let receipt = json.read(receipt_path)?.require(Receipt)?
  let output = fp"{root}/outputs/{dep}.txt"
  fail f"{dep}: receipt names {receipt.task}" when receipt.task != dep
  fail f"{dep}: built by closure {receipt.version}" when receipt.version != closure.VERSION
  fail f"{dep}: output does not match its receipt" when hash.sha256(output)?.hex() != receipt.output
  Input(values_of(output.read_text()?), hash.sha256(receipt_path)?.hex())
}

let started = time.boottime()?
let root = fp"{args[0]}"
let name = args[1]
if args.len() == 4 {
  arrive(fp"{args[2]}", name, args[3] as Int)
}

let graph = json.read(fp"{root}/graph.json")?.require(List[Task])?
let task = (graph |> where .name == name)[0]
var inputs: List[Int] = []
var input_digest = ""
var dep_digests: Map[Str] = {}

if task.input != null {
  let input = fp"{root}/{task.input}"
  input_digest = hash.sha256(input)?.hex()
  inputs = [line as Int for line in input.read_text()?.trim().split("\n")]
} else {
  for dep in task.deps {
    let input = dependency(root, dep)?
    dep_digests[dep] = input.receipt
    inputs = if inputs.is_empty() { input.values } else { [(inputs[i] + input.values[i]) % closure.MOD for i in range(inputs.len())] }
  }
}

let results = [closure.apply(x) for x in inputs]
let lines = [f"{name} {closure.VERSION}", @[f"{value}" for value in results]]
let output = fp"{root}/outputs/{name}.txt"
output.write_atomic(lines.join("\n") + "\n")
let receipt = Receipt(task: name, version: closure.VERSION, output: hash.sha256(output)?.hex(), input: input_digest, deps: dep_digests)
fp"{root}/receipts/{name}.json".write_atomic(json.encode(receipt)?)
let finished = time.boottime()?
fp"{root}/traces/{name}.json".write_atomic(json.encode({task: name, start: started, end: finished})?)
