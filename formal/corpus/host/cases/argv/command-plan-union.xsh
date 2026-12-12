# host-trace {"section": "11.4", "model": {"target": {"single": {"str": "true"}}, "typed": true, "args": [{"splice": {"list": [{"str": "-cf"}, {"path": "6172636869766520312e746172"}, {"path": "6461746120312e637376"}]}}]}}
let out = p"archive 1.tar"
let inputs = [p"data 1.csv"]
let argv: List[Union[Str, Path]] = ["true", "-cf", out, @inputs]
let plan = process.command_argv("true", argv)
let status = process.run(plan)?
print $status.success
