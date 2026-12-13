type Job = {argv: List[Str]}
let job = Job(argv: ["echo", "hi"])
run @job.argv
