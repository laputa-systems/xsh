use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use xsh_registry::CORE_BUILTIN_SYMBOLS;
use xsh_registry::symbols::preloaded_symbol_names;

fn main() {
    println!("cargo:rerun-if-changed=crates/xsh-registry/src/lib.rs");
    println!("cargo:rerun-if-changed=crates/xsh-registry/src/errors.rs");
    println!("cargo:rerun-if-changed=crates/xsh-registry/src/records.rs");
    println!("cargo:rerun-if-changed=crates/xsh-registry/src/runtime_op.rs");
    println!("cargo:rerun-if-changed=crates/xsh-registry/src/signature/mod.rs");
    println!("cargo:rerun-if-changed=crates/xsh-registry/src/signature/modules.rs");
    println!("cargo:rerun-if-changed=crates/xsh-registry/src/signature/methods.rs");
    println!("cargo:rerun-if-changed=crates/xsh-registry/src/signature/builders.rs");
    println!("cargo:rerun-if-changed=crates/xsh-registry/src/signature/streams.rs");
    println!("cargo:rerun-if-changed=crates/xsh-registry/src/symbols.rs");
    println!("cargo:rerun-if-changed=crates/xsh-registry/src/types.rs");
    println!("cargo:rerun-if-changed=crates/xsh-registry/src/managed_resource.rs");
    println!("cargo:rerun-if-changed=build.rs");

    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR set"));
    write_symbols(&preloaded_symbol_names(), &root);
    write_runtime_ops();
    build_native_boundaries(&root);
}

/// Writes the runtime operations the standard API registry declares, so
/// decoding an image operation validates against static data instead of
/// building the registry.
fn write_runtime_ops() {
    let spec = xsh_registry::signature::api_spec();
    let mut ops = Vec::new();
    for module in &spec.modules {
        for function in &module.sig.functions {
            for overload in &function.overloads {
                ops.push(overload.op);
            }
        }
    }
    for receiver in &spec.methods {
        for method in &receiver.methods {
            for overload in &method.overloads {
                ops.push(overload.sig.op);
            }
        }
    }
    for resource in xsh_registry::ManagedResource::ALL {
        if let Some(op) = resource.release_op() {
            ops.push(op);
        }
    }
    ops.sort_by_key(|op| *op as u16);
    ops.dedup();
    let mut output = String::from("#[allow(dead_code)]\npub(crate) static REGISTERED_RUNTIME_OPS: &[RuntimeOp] = &[\n");
    for op in &ops {
        output.push_str(&format!("    RuntimeOp::{:?},\n", op));
    }
    output.push_str("];\n\n#[allow(dead_code)]\npub(crate) fn registered_runtime_op(raw: u16) -> Option<RuntimeOp> {\n    match raw {\n");
    for op in &ops {
        output.push_str(&format!("        {} => Some(RuntimeOp::{:?}),\n", *op as u16, op));
    }
    output.push_str("        _ => None,\n    }\n}\n");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR set"));
    let path = out_dir.join("runtime_ops.rs");
    fs::write(&path, output).unwrap_or_else(|err| panic!("failed to write '{}': {err}", path.display()));
}

macro_rules! spelling_hash_fn {
    ($($item:tt)*) => {
        $($item)*
        const SPELLING_HASH_SOURCE: &str = stringify!($($item)*);
    };
}

spelling_hash_fn! {
    #[inline]
    pub(crate) fn spelling_hash(bytes: &[u8]) -> u32 {
        const MULTIPLIER: u64 = 0x517c_c1b7_2722_0a95;
        let mut hash = bytes.len() as u64;
        let mut rest = bytes;
        while rest.len() >= 8 {
            let word = u64::from_le_bytes([
                rest[0], rest[1], rest[2], rest[3], rest[4], rest[5], rest[6], rest[7],
            ]);
            hash = (hash.rotate_left(5) ^ word).wrapping_mul(MULTIPLIER);
            rest = &rest[8..];
        }
        if !rest.is_empty() {
            let mut tail = [0u8; 8];
            tail[..rest.len()].copy_from_slice(rest);
            hash = (hash.rotate_left(5) ^ u64::from_le_bytes(tail)).wrapping_mul(MULTIPLIER);
        }
        (hash >> 32) as u32
    }
}

fn write_symbols(symbols: &[String], root: &Path) {
    let mut blob = Vec::new();
    let mut ranges = Vec::new();
    for symbol in symbols {
        let start = u32::try_from(blob.len()).expect("symbol blob exceeds u32 offsets");
        let len = u16::try_from(symbol.len()).expect("symbol exceeds u16 length");
        blob.extend_from_slice(symbol.as_bytes());
        ranges.push((start, len));
    }

    let mut output = String::new();
    output.push_str("#[repr(align(64))]\n");
    output
        .push_str("pub(crate) struct AlignedSymbolBytes<const N: usize>(pub(crate) [u8; N]);\n\n");
    output.push_str(&format!(
        "pub(crate) const CORE_BUILTIN_COUNT: u32 = {};\n",
        CORE_BUILTIN_SYMBOLS.len()
    ));
    output.push_str(&format!(
        "pub(crate) const PRELOADED_SYMBOL_COUNT: u32 = {};\n\n",
        symbols.len()
    ));
    output.push_str(&format!(
        "pub(crate) static PRELOADED_SYMBOL_TEXT: AlignedSymbolBytes<{}> = AlignedSymbolBytes(*b\"",
        blob.len()
    ));
    for byte in &blob {
        match *byte {
            b'\\' => output.push_str("\\\\"),
            b'"' => output.push_str("\\\""),
            byte if byte.is_ascii_graphic() || byte == b' ' => output.push(byte as char),
            byte => output.push_str(&format!("\\x{byte:02x}")),
        }
    }
    output.push_str("\");\n\n");
    output.push_str(
        "pub(crate) static PRELOADED_SYMBOL_STR: &str = match std::str::from_utf8(&PRELOADED_SYMBOL_TEXT.0) {\n    Ok(text) => text,\n    Err(_) => panic!(\"preloaded symbol text is not UTF-8\"),\n};\n\n",
    );
    output.push_str(&format!(
        "pub(crate) static PRELOADED_SYMBOL_RANGES: [(u32, u16); {}] = [\n",
        ranges.len()
    ));
    for (symbol, (start, len)) in symbols.iter().zip(ranges) {
        output.push_str(&format!("    ({start}, {len}), // {symbol}\n"));
    }
    output.push_str("];\n\n");

    let index_type = if symbols.len() < usize::from(u16::MAX) { "u16" } else { "u32" };
    let empty = if index_type == "u16" { u32::from(u16::MAX) } else { u32::MAX };
    output.push_str(&format!("pub(crate) type PreloadedIndex = {index_type};\n"));
    output.push_str(&format!(
        "pub(crate) const PRELOADED_TABLE_EMPTY: PreloadedIndex = {empty};\n\n"
    ));

    let mut order: Vec<usize> = (0..symbols.len()).collect();
    order.sort_by(|left, right| symbols[*left].as_bytes().cmp(symbols[*right].as_bytes()));
    let mut ranks = vec![0u32; symbols.len()];
    for (rank, index) in order.iter().enumerate() {
        ranks[*index] = u32::try_from(rank).expect("rank fits u32");
    }
    assert!(
        order.windows(2).all(|pair| symbols[pair[0]] != symbols[pair[1]]),
        "preloaded symbols must be distinct"
    );
    output.push_str(&format!(
        "pub(crate) static PRELOADED_SYMBOL_RANK: [PreloadedIndex; {}] = [",
        symbols.len()
    ));
    for rank in &ranks {
        output.push_str(&format!("{rank},"));
    }
    output.push_str("];\n\n");

    let slots = (symbols.len() * 2).next_power_of_two().max(2);
    let mut table = vec![empty; slots];
    for (index, symbol) in symbols.iter().enumerate() {
        let mut slot = spelling_hash(symbol.as_bytes()) as usize & (slots - 1);
        while table[slot] != empty {
            slot = (slot + 1) & (slots - 1);
        }
        table[slot] = u32::try_from(index).expect("symbol index fits u32");
    }
    output.push_str(&format!(
        "pub(crate) static PRELOADED_SYMBOL_TABLE: [PreloadedIndex; {slots}] = ["
    ));
    for entry in &table {
        output.push_str(&format!("{entry},"));
    }
    output.push_str("];\n\n");
    output.push_str(SPELLING_HASH_SOURCE);
    output.push('\n');

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR set"));
    let path = out_dir.join("preloaded_symbols.rs");
    fs::write(&path, output)
        .unwrap_or_else(|err| panic!("failed to write '{}': {err}", path.display()));

    let _ = root;
}

fn build_native_boundaries(root: &Path) {
    use std::process::Command;
    let target = env::var("TARGET").expect("TARGET set");
    let normalized = target.replace('-', "_");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR set"));
    let setting = |name: &str| {
        let names = [format!("{name}_{target}"), format!("{name}_{normalized}"),
            format!("{name}_{}", normalized.to_uppercase()), format!("TARGET_{name}"), name.to_string()];
        for key in names {
            println!("cargo:rerun-if-env-changed={key}");
            if let Ok(value) = env::var(&key) { return Some(value); }
        }
        None
    };
    let run = |tool: String, args: Vec<String>| {
        let words = c_build_words(&tool);
        let executable = words.first().expect("C build tool must not be empty");
        let status = Command::new(executable).args(&words[1..]).args(args).status()
            .unwrap_or_else(|error| panic!("cannot execute {executable}: {error}"));
        assert!(status.success(), "C numeric boundary build failed: {executable}");
    };
    let compiler = setting("CC").unwrap_or_else(|| "cc".to_string());
    let archiver = setting("AR").unwrap_or_else(|| "ar".to_string());
    let mut flags: Vec<String> = c_build_words(&setting("CFLAGS").unwrap_or_default());
    flags.extend(["-std=c11".into(), "-O2".into(), "-fPIC".into(), "-c".into(),
        root.join("src/modules/numeric/long_double.c").display().to_string(), "-o".into(), out.join("long_double.o").display().to_string()]);
    run(compiler.clone(), flags);
    let mut startup_flags = c_build_words(&setting("CFLAGS").unwrap_or_default());
    startup_flags.extend(["-std=c11".into(), "-O2".into(), "-fPIC".into(), "-c".into(),
        root.join("src/startup_stdio.c").display().to_string(), "-o".into(), out.join("startup_stdio.o").display().to_string()]);
    run(compiler.clone(), startup_flags);
    println!("cargo:rerun-if-changed=src/startup_stdio.c");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        for argument in ["-stack_size", "0x1000000"] {
            println!("cargo:rustc-link-arg-bin=xsh={argument}");
        }
    }
    // grep, sed and awk use one POSIX regex engine with C-locale classes on every
    // host, so a pattern matches the same bytes everywhere. It is musl 1.2.5's
    // with the fix that third_party/musl-regex/README.md names, which a musl
    // target's own libc does not have.
    let dir = root.join("third_party/musl-regex");
    let mut objects = Vec::new();
    for name in ["regcomp", "regexec", "regerror", "tre-mem", "locale"] {
        let source = dir.join(format!("{name}.c"));
        let object = out.join(format!("musl-{name}.o"));
        let mut args = c_build_words(&setting("CFLAGS").unwrap_or_default());
        // The matcher's loops over a few tags are slower unrolled or as calls of memset.
        args.extend(["-std=c11".into(), "-Os".into(), "-fno-builtin".into(), "-fPIC".into(), "-I".into(), dir.display().to_string(),
            "-include".into(), dir.join("shim.h").display().to_string(), "-c".into(), source.display().to_string(),
            "-o".into(), object.display().to_string()]);
        run(compiler.clone(), args);
        objects.push(object.display().to_string());
    }
    let mut args = vec!["crs".into(), out.join("libxsh_musl_regex.a").display().to_string()];
    args.extend(objects);
    run(archiver.clone(), args);
    // Each file and not the directory: a fresh checkout's directories are newer than a build that
    // another CI job made, so Cargo would run this again and compile the crate a second time.
    let mut names: Vec<_> = fs::read_dir(&dir)
        .expect("read third_party/musl-regex")
        .map(|entry| entry.expect("list third_party/musl-regex").file_name())
        .collect();
    names.sort();
    for name in names {
        println!("cargo:rerun-if-changed=third_party/musl-regex/{}", name.display());
    }
    println!("cargo:rustc-link-lib=static=xsh_musl_regex");
    run(archiver, vec!["crs".into(), out.join("libxsh_numeric.a").display().to_string(), out.join("long_double.o").display().to_string(), out.join("startup_stdio.o").display().to_string()]);
    println!("cargo:rerun-if-changed=src/modules/numeric/long_double.c");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=xsh_numeric");
    if !target.contains("musl") {
        println!("cargo:rustc-link-lib=m");
    }
}


fn c_build_words(input: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut escaped = false;
    let mut started = false;
    for character in input.chars() {
        if escaped { word.push(character); escaped = false; }
        else if character == '\\' && quote != Some('\'') { escaped = true; started = true; }
        else if quote == Some(character) { quote = None; }
        else if quote.is_none() && matches!(character, '\'' | '"') { quote = Some(character); started = true; }
        else if quote.is_none() && character.is_whitespace() {
            if started { words.push(std::mem::take(&mut word)); started = false; }
        } else { word.push(character); started = true; }
    }
    assert!(!escaped && quote.is_none(), "unterminated quote or escape in C build setting");
    if started { words.push(word); }
    words
}
