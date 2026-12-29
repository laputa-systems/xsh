# XSH Charter

**Make system work as immediate as shell. Make every effect legible.**

XSH is a standalone systems language. It gives people and agents the same way to inspect, compose, and change a machine. In Laputa, that makes the system scriptable end to end without making Laputa a prerequisite for using XSH anywhere else.

**[The north star](https://github.com/laputa-systems/stuff/blob/main/docs/north-star.md):** Laputa becomes one typed XSH source tree that builds, configures, runs, updates and repairs the system. XSH replaces glue, not products, and stays useful without Laputa.

- **Keep the substrate small.** Put host primitives and guarantees below the language, and policy in XSH when it can express it cleanly. A port earns its place by deleting a parallel implementation or making behavior easier to own, not by moving line counts. Keep real interoperability; cut subprocesses that only translate between two parts of our own stack.
- **Give agents values, not transcripts.** Paths, processes, diagnostics, syntax, test plans, and results should compose as values. Render terminal output from those values. Nobody should write another parser just to shard a test run or locate a lint finding.
- **Change the language without guessing.** Lean, executable definitions, and tests own behavior. Pin down observable semantics before a large runtime change; judge it with real scripts, diagnostics, and optimized builds. Keep the language learnable: a small model succeeding on fresh work in a clean room counts for more than a guide that reads well.

Start here for direction, the [design notes](DESIGN.md) for rationale, and the [roadmap](roadmap.md) for what to do next. For fleet-owned work this charter applies the [Fleet Creed](https://github.com/laputa-systems/stuff/blob/main/docs/charter.md).
