# host-trace {"section": "10.3", "model": {"writes": [{"print": [{"str": "before"}]}, {"eprint": [{"str": "warn"}]}, {"child": "stdout", "text": "child out\n"}, {"child": "stderr", "text": "child err\n"}, {"print": [{"str": "after"}]}]}}
print before
eprint warn
const child = r"""printf "child out\n"; printf "child err\n" >&2"""
run sh -c $child
print after
