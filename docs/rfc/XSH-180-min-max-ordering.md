# XSH-180: Define the ordering used by min and max

Status: accepted

## Motivation

The previous extrema contract admitted values without a defined ordering,
including lists, Result values, and records containing opaque values. NaN used
type-name comparison, and terminal and keyed reductions could choose different
items on ties. A finite Float and Duration comparison fix addressed numeric
values but left these cases unspecified.

## Decision

Extrema accept Bool, Int, UInt, Float, Duration, Str, Path, and records whose
fields recursively satisfy the same rule. Lists, Result, Any, and opaque values
are rejected. Record fields compare in sorted name order and values compare
recursively. Floats use numeric order, including infinities. Signed zeros compare
equal. Any NaN produces an `unordered-extrema` error, including in a singleton
or nested record. Comparing different scalar kinds, including in corresponding
record fields, produces the same error. The first item wins ties in terminal and keyed reductions.
Dynamic reduction modes validate their values at runtime. Empty input, source
errors, and producer cleanup retain their existing behavior. Sort keys retain
their separate domain.

## Alternatives

A total order over every value would require ordering opaque values and variant
payloads. The selected domain gives extrema a defined order without adding
those rules. A total Float order would place NaN among numeric values; rejecting
NaN avoids introducing that convention solely for extrema.

