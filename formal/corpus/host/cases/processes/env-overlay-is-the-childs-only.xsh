# host-trace {"section": "11.6", "model": {"check": "env", "parent": {"XSH_CASE_NAME": "parent"}, "words": {"XSH_CASE_NAME": "child"}}}
env ({XSH_CASE_NAME: "parent"}) {
  let child = run.text XSH_CASE_NAME=child printenv XSH_CASE_NAME
  let parent = run.text printenv XSH_CASE_NAME
  io.write_stdout(child)
  io.write_stdout(parent)
}
