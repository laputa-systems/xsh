# host-trace {"section": "10.3", "model": {"writes": [{"print": [{"str": "buffered"}]}, {"print": [{"str": "now"}], "flush": true}, {"eprint": [{"str": "late"}]}, {"eprint": [{"str": "early"}], "flush": true}]}}
print buffered
print --flush now
eprint late
eprint --flush early
