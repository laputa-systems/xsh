p"output.txt".write(
  """done
""",
)
p"host.key".write("not a real key\n", mode: 0o600)
