use kernels

if args.len() != 1 or args[0] not in ["short", "long"] { exit 2 }
let limit = if args[0] == "short" { 1024 } else { 16777216 }
print f"{kernels.kernel_a(limit)}"
print f"{kernels.hybrid_kernel(limit)}"
