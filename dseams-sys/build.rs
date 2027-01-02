// Copyright (c) d-SEAMS developers
//! Find libseams for the raw bindings.
//!
//! The declarations in src/lib.rs are generated ahead of time from
//! include/seams.h, so this script only has to link the library:
//!
//! 1. `SEAMS_LIBDIR` (or `SEAMS_LIB_DIR`): link the shared libseams in that
//!    directory. `SEAMS_INCLUDE` optionally names the header directories.
//! 2. Feature `bundled`: compile the C API from the pinned seams-core sources
//!    in `vendor/` (or a checkout named by `SEAMS_SOURCE_DIR`).
//! 3. Otherwise: pkg-config module `seams`, this crate's minor or newer
//!    within the same major. A patch release keeps the C interface.
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// The rgsafemath headers that the engine includes. vendor.py copies the same list.
#[cfg(feature = "bundled")]
const RGSAFEMATH_HEADERS: [&str; 10] = [
    "rgsafemath.h",
    "rgsafemath.hpp",
    "rgsafemath_exact.hpp",
    "rgsafemath_geometry.hpp",
    "rgsafemath_lanes.hpp",
    "rgsafemath_lanes_body.hpp",
    "rgsafemath_lanes_each.hpp",
    "rgsafemath_log.hpp",
    "rgsafemath_scalar.hpp",
    "rgsafemath_version.h",
];

#[derive(Clone, Copy, Default)]
struct ReaderFeatures {
    chemfiles: bool,
    readcon: bool,
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=sources.txt");
    println!("cargo:rustc-check-cfg=cfg(seams_bundled)");
    for var in [
        "DOCS_RS",
        "SEAMS_LIBDIR",
        "SEAMS_LIB_DIR",
        "SEAMS_INCLUDE",
        "SEAMS_SOURCE_DIR",
        "EIGEN3_INCLUDE_DIR",
    ] {
        println!("cargo:rerun-if-env-changed={var}");
    }

    // rustdoc does not link, and docs.rs has no libseams. Dependents still
    // read DEP_SEAMS_CHEMFILES and DEP_SEAMS_READCON, so publish the off state.
    if env::var_os("DOCS_RS").is_some() {
        export_reader_features(ReaderFeatures::default());
        return;
    }

    if let Some(dir) = env::var_os("SEAMS_LIBDIR").or_else(|| env::var_os("SEAMS_LIB_DIR")) {
        let features = link_prebuilt(&PathBuf::from(dir));
        export_reader_features(features);
        return;
    }

    #[cfg(feature = "bundled")]
    export_reader_features(build_bundled());
    #[cfg(not(feature = "bundled"))]
    export_reader_features(probe_pkg_config());
}

fn export_reader_features(features: ReaderFeatures) {
    println!("cargo:chemfiles={}", u8::from(features.chemfiles));
    println!("cargo:readcon={}", u8::from(features.readcon));
}

fn crate_version() -> (u32, u32) {
    let major = env::var("CARGO_PKG_VERSION_MAJOR")
        .unwrap()
        .parse()
        .unwrap();
    let minor = env::var("CARGO_PKG_VERSION_MINOR")
        .unwrap()
        .parse()
        .unwrap();
    (major, minor)
}

/// Read one `#define NAME <integer>` from a version header.
/// Accepts a bare integer, a parenthesized integer, and a trailing comment.
/// `NAME` must be a whole token, so `SEAMS_VERSION_MAJOR` does not match
/// `SEAMS_VERSION_MAJOR_EXTRA`. A commented-out define is ignored, and the
/// digits must be the whole expression: `(1+2)` is not the value 1.
fn header_u32(text: &str, name: &str) -> Option<u32> {
    text.lines().find_map(|line| {
        let line = line.trim();
        if line.starts_with("//") || line.starts_with("/*") || line.starts_with('*') {
            return None;
        }
        let rest = line.strip_prefix("#define")?;
        let rest = rest.strip_prefix(|c: char| c.is_ascii_whitespace())?;
        let rest = rest.trim_start().strip_prefix(name)?;
        if !(rest.starts_with(|c: char| c.is_ascii_whitespace()) || rest.starts_with('(')) {
            return None;
        }
        let mut rest = rest.trim_start();
        let mut wrapped = 0u32;
        while let Some(inner) = rest.strip_prefix('(') {
            wrapped += 1;
            rest = inner.trim_start();
        }
        let end = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        if end == 0 {
            return None;
        }
        let value = rest[..end].parse().ok()?;
        let mut after = rest[end..].trim_start();
        for _ in 0..wrapped {
            after = after.strip_prefix(')')?.trim_start();
        }
        if after.is_empty() || after.starts_with("//") || after.starts_with("/*") {
            Some(value)
        } else {
            None
        }
    })
}

/// Same-major libseams, at least this crate's minor. A later minor only adds
/// functions. A patch release keeps the interface, so the patch is not a floor.
/// A different major does not link.
fn check_header_version(include: &[PathBuf]) {
    let Some(header) = include
        .iter()
        .map(|dir| dir.join("seams_version.h"))
        .find(|path| path.is_file())
    else {
        return;
    };
    let text = fs::read_to_string(&header).unwrap();
    let field = |name: &str| -> Option<u32> { header_u32(&text, name) };
    let (Some(major), Some(minor)) = (field("SEAMS_VERSION_MAJOR"), field("SEAMS_VERSION_MINOR"))
    else {
        return;
    };
    let (want_major, want_minor) = crate_version();
    if major != want_major || minor < want_minor {
        panic!(
            "{} is libseams {major}.{minor}; dseams-sys {} needs {want_major}.x at or above {want_major}.{want_minor}",
            header.display(),
            env::var("CARGO_PKG_VERSION").unwrap()
        );
    }
}

fn export_include(include: &[PathBuf]) {
    if include.is_empty() {
        return;
    }
    let joined = env::join_paths(include).unwrap();
    println!("cargo:include={}", joined.to_string_lossy());
}

/// Dependents read this as `DEP_SEAMS_RPATH`; the dseams crate turns it into
/// an rpath for its own tests and examples.
fn export_rpath(dirs: &[PathBuf]) {
    if dirs.is_empty() {
        return;
    }
    let joined = env::join_paths(dirs).unwrap();
    println!("cargo:rpath={}", joined.to_string_lossy());
}

/// `1`, `1.2`, `1.2.3`. Rejects empty pieces so `libseams.so.p` and
/// `libseams.so.bak` are not shared libraries.
fn is_numeric_version(text: &str) -> bool {
    let mut saw_digit = false;
    let mut dot = false;
    for c in text.chars() {
        if c.is_ascii_digit() {
            saw_digit = true;
            dot = false;
        } else if c == '.' && !dot && saw_digit {
            dot = true;
        } else {
            return false;
        }
    }
    saw_digit && !dot
}

fn is_shared_seams(file_name: &str) -> bool {
    if file_name == "libseams.so"
        || file_name == "libseams.dylib"
        || file_name == "libseams.dll"
        || file_name == "seams.dll"
        || file_name == "libseams.dll.a"
        || file_name == "seams.lib"
        || file_name == "libseams.lib"
    {
        return true;
    }
    if let Some(rest) = file_name.strip_prefix("libseams.so.") {
        return is_numeric_version(rest);
    }
    if let Some(rest) = file_name
        .strip_prefix("libseams.")
        .and_then(|name| name.strip_suffix(".dylib"))
    {
        return is_numeric_version(rest);
    }
    false
}

fn link_prebuilt(dir: &Path) -> ReaderFeatures {
    let mut saw_dylib = false;
    let mut saw_static = false;
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("SEAMS_LIBDIR={}: {e}", dir.display()))
    {
        let Ok(entry) = entry else {
            continue;
        };
        // Meson keeps objects in a directory named libseams.so.p next to the
        // library. A directory is not something the linker can open.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if !(kind.is_file() || kind.is_symlink()) {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if is_shared_seams(&name) {
            saw_dylib = true;
        } else if name == "libseams.a" {
            saw_static = true;
        }
    }
    let kind = if saw_dylib {
        "dylib"
    } else if saw_static {
        "static"
    } else {
        panic!("SEAMS_LIBDIR={} holds no libseams", dir.display());
    };
    println!("cargo:rustc-link-search=native={}", dir.display());
    println!("cargo:rustc-link-lib={kind}=seams");

    let mut include: Vec<PathBuf> = match env::var_os("SEAMS_INCLUDE") {
        Some(dirs) => env::split_paths(&dirs).collect(),
        None => Vec::new(),
    };
    if include.is_empty() {
        // An install prefix keeps the headers next to lib/.
        if let Some(prefix) = dir.parent() {
            if prefix.join("include/seams.h").is_file() {
                include.push(prefix.join("include"));
            }
        }
    }
    if let Some(missing) = include.iter().find(|d| !d.is_dir()) {
        panic!(
            "SEAMS_INCLUDE names {}, which is not a directory",
            missing.display()
        );
    }
    if !include.is_empty() && !include.iter().any(|d| d.join("seams.h").is_file()) {
        panic!(
            "no seams.h under SEAMS_INCLUDE={}",
            env::join_paths(&include).unwrap().to_string_lossy()
        );
    }
    check_header_version(&include);
    export_include(&include);
    export_rpath(&[dir.to_path_buf()]);
    prebuilt_reader_features(dir)
}

/// True when a pkg-config or Meson fragment turns the feature on.
/// `NAME=0` and a bare mention in `build.ninja` do not count: Meson prints
/// the option name for a disabled reader.
fn define_token_enabled(text: &str, name: &str) -> bool {
    let on = format!("-D{name}");
    let on_one = format!("-D{name}=1");
    let eq_one = format!("{name}=1");
    text.lines().any(|line| {
        let line = line.trim();
        // A full-line comment, including a disabled flag Meson echoes, is off.
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            return false;
        }
        let code = match line.split_once('#') {
            Some((code, _)) => code,
            None => line,
        };
        code.split_whitespace().any(|raw| {
            let token = raw.trim_matches(|c: char| matches!(c, '"' | '\'' | ','));
            token == on || token == on_one || token == eq_one
        })
    })
}

fn prebuilt_reader_features(dir: &Path) -> ReaderFeatures {
    let mut text = String::new();
    let parent = dir.parent().unwrap_or(dir);
    for base in [dir, parent] {
        for rel in [
            "pkgconfig/seams.pc",
            "meson-private/seams.pc",
            "meson-uninstalled/seams-uninstalled.pc",
            "meson-uninstalled/seams.pc",
            "seams.pc",
        ] {
            if let Ok(found) = fs::read_to_string(base.join(rel)) {
                text.push_str(&found);
                text.push('\n');
            }
        }
    }
    ReaderFeatures {
        chemfiles: define_token_enabled(&text, "SEAMS_HAS_CHEMFILES"),
        readcon: define_token_enabled(&text, "SEAMS_HAS_READCON"),
    }
}

#[cfg(not(feature = "bundled"))]
fn probe_pkg_config() -> ReaderFeatures {
    let (major, minor) = crate_version();
    let lib = pkg_config::Config::new()
        .range_version(format!("{major}.{minor}.0").as_str()..format!("{}.0.0", major + 1).as_str())
        .probe("seams")
        .unwrap_or_else(|e| {
            panic!(
                "libseams not found. Set SEAMS_LIBDIR to the directory holding libseams, \
                 add the directory holding seams.pc to PKG_CONFIG_PATH, \
                 or enable the `bundled` feature.\n{e}"
            )
        });
    check_header_version(&lib.include_paths);
    export_include(&lib.include_paths);
    export_rpath(&lib.link_paths);
    ReaderFeatures {
        chemfiles: pkg_define_enabled(&lib, "SEAMS_HAS_CHEMFILES"),
        readcon: pkg_define_enabled(&lib, "SEAMS_HAS_READCON"),
    }
}

#[cfg(not(feature = "bundled"))]
fn pkg_define_enabled(lib: &pkg_config::Library, name: &str) -> bool {
    match lib.defines.get(name) {
        Some(Some(value)) => value != "0",
        Some(None) => true,
        None => false,
    }
}

#[cfg(feature = "bundled")]
fn source_root(manifest: &Path) -> PathBuf {
    let vendored = manifest.join("vendor");
    if vendored.join("src/seams_api.cpp").is_file() {
        return vendored;
    }
    if let Some(dir) = env::var_os("SEAMS_SOURCE_DIR") {
        let checkout = PathBuf::from(dir);
        if checkout.join("src/seams_api.cpp").is_file() {
            return checkout;
        }
        panic!(
            "SEAMS_SOURCE_DIR={} is not a seams-core checkout",
            checkout.display()
        );
    }
    panic!(
        "feature `bundled` needs the seams-core sources: run `python3 dseams-sys/vendor.py` \
         in the dseams-rs repository, or set SEAMS_SOURCE_DIR to a seams-core checkout \
         at the tag in seams-core.env"
    );
}

#[cfg(feature = "bundled")]
fn eigen_include(root: &Path) -> Vec<PathBuf> {
    let vendored = root.join("eigen");
    if vendored.join("Eigen/Core").is_file() {
        return vec![vendored];
    }
    if let Ok(dir) = env::var("EIGEN3_INCLUDE_DIR") {
        return vec![PathBuf::from(dir)];
    }
    match pkg_config::Config::new()
        .atleast_version("3.4.0")
        .cargo_metadata(false)
        .probe("eigen3")
    {
        Ok(lib) => lib.include_paths,
        Err(e) => {
            panic!("Eigen >= 3.4.0 not found (vendor/eigen, EIGEN3_INCLUDE_DIR, pkg-config): {e}")
        }
    }
}

#[cfg(feature = "bundled")]
fn build_bundled() -> ReaderFeatures {
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
    if target_arch != "x86_64" {
        panic!(
            "the bundled libseams needs x86_64 (shell_classify.cpp uses AVX2 intrinsics); \
             on {target_arch} build without it and link an installed libseams"
        );
    }
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = source_root(&manifest);
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let vendored_linkcell = root.join("linkcell");
    let wrapped_linkcell = root.join("subprojects/linkcell");
    let (linkcell, linkcell_error) = [
        (vendored_linkcell.clone(), vendored_linkcell.join("error.cpp")),
        (wrapped_linkcell.join("include"), wrapped_linkcell.join("src/error.cpp")),
    ]
    .into_iter()
    .find(|(include, error)| {
        include.join("linkcell.hpp").is_file() && include.join("linkcell.h").is_file() && error.is_file()
    })
    .expect("bundled libseams needs LinkCell headers and error.cpp: run vendor.py or download the LinkCell subproject");
    println!("cargo:rerun-if-changed={}", linkcell.display());
    println!("cargo:rerun-if-changed={}", linkcell_error.display());

    let rgsafemath = [root.join("rgsafemath"), root.join("subprojects/rgsafemath/include")]
        .into_iter()
        .find(|dir| {
            RGSAFEMATH_HEADERS
                .iter()
                .all(|name| dir.join(name).is_file())
        })
        .expect("bundled libseams needs the rgsafemath headers: run vendor.py or download the rgsafemath subproject");
    println!("cargo:rerun-if-changed={}", rgsafemath.display());
    let header = fs::read_to_string(rgsafemath.join("rgsafemath_version.h"))
        .expect("cannot read rgsafemath_version.h");
    assert!(
        header
            .lines()
            .any(|line| line.trim() == "#define RGSAFEMATH_VERSION_STRING \"0.28.1\""),
        "the rgsafemath headers must match rgsafemath-capi 0.28.1"
    );
    println!("cargo:rustc-cfg=seams_bundled");

    println!(
        "cargo:rerun-if-changed={}",
        root.join("include/seams_version.h.in").display()
    );
    let template = fs::read_to_string(root.join("include/seams_version.h.in")).unwrap();
    let header = template
        .replace("@MAJOR@", &env::var("CARGO_PKG_VERSION_MAJOR").unwrap())
        .replace("@MINOR@", &env::var("CARGO_PKG_VERSION_MINOR").unwrap())
        .replace("@PATCH@", &env::var("CARGO_PKG_VERSION_PATCH").unwrap())
        .replace(
            "@STRING@",
            &format!(
                "{}.{}.{}",
                env::var("CARGO_PKG_VERSION_MAJOR").unwrap(),
                env::var("CARGO_PKG_VERSION_MINOR").unwrap(),
                env::var("CARGO_PKG_VERSION_PATCH").unwrap()
            ),
        );
    let generated = out.join("include");
    fs::create_dir_all(&generated).unwrap();
    fs::write(generated.join("seams_version.h"), header).unwrap();

    let mut core = Vec::new();
    let mut avx2 = Vec::new();
    for line in fs::read_to_string(manifest.join("sources.txt"))
        .unwrap()
        .lines()
    {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (bucket, rel) = match line.split_once(':') {
            Some(("avx2", rel)) => (&mut avx2, rel.trim()),
            Some((tag, _)) => panic!("sources.txt: unknown tag {tag}"),
            None => (&mut core, line),
        };
        let path = root.join(rel);
        println!("cargo:rerun-if-changed={}", path.display());
        bucket.push(path);
    }

    let eigen = eigen_include(&root);
    let chemfiles = pkg_config::Config::new()
        .range_version("0.10.4".."0.11")
        .probe("chemfiles")
        .ok();
    let readcon = pkg_config::Config::new()
        .atleast_version("0.19.0")
        .probe("readcon-core")
        .ok();
    let features = ReaderFeatures {
        chemfiles: chemfiles.is_some(),
        readcon: readcon.is_some(),
    };
    let base = || {
        let mut build = cc::Build::new();
        build
            .cpp(true)
            .std("c++20")
            .opt_level(2)
            .warnings(false)
            .flag("-w")
            .flag("-fopenmp")
            .define("SEAMS_EH_STATIC", None)
            .define("LINKCELL_EH_STATIC", None)
            .define("SEAMS_HAS_OPENMP", "1")
            .define("SEAMS_HAS_LINKCELL", "1")
            .define("SEAMS_HAS_RGSAFEMATH", "1")
            .flag_if_supported("-ffp-contract=off")
            .include(&rgsafemath)
            .define("EIGEN_MPL2_ONLY", None)
            .include(root.join("src/include/internal"))
            .include(root.join("include"))
            .include(&generated)
            .include(&linkcell)
            .includes(&eigen);
        if let Some(dependency) = &chemfiles {
            build
                .define("SEAMS_HAS_CHEMFILES", "1")
                .includes(&dependency.include_paths);
        }
        if let Some(dependency) = &readcon {
            build
                .define("SEAMS_HAS_READCON", "1")
                .includes(&dependency.include_paths);
        }
        if env::var_os("CARGO_CFG_DEBUG_ASSERTIONS").is_none() {
            build.define("NDEBUG", None);
        }
        build
    };

    let mut objects = Vec::new();
    let mut simd = base();
    // The file takes AVX2 and FMA from a target pragma below its includes, so
    // the inline code of the headers stays baseline.
    // Object names follow the source path, and the baseline copy of the same
    // file is built below, so this one gets a directory of its own.
    simd.out_dir(PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("avx2"));
    simd.define("SEAMS_SHELL_AVX2_VARIANT", "1").files(&avx2);
    objects.extend(simd.compile_intermediates());

    let mut lib = base();
    lib.define("SEAMS_SHELL_AVX2", "1");
    lib.files(&core).file(linkcell_error).objects(&objects);
    let compiler = lib.get_compiler();
    lib.compile("seams_bundled");

    println!("cargo:rustc-link-lib={}", openmp_link_name(&compiler));
    // rustc links with lld or cc, not g++. GCC's private dir holds libstdc++ and libgomp.
    let mut runtime_dirs = add_cxx_lib_search(&compiler);
    for dir in chemfiles
        .iter()
        .chain(readcon.iter())
        .flat_map(|dep| dep.link_paths.iter().cloned())
    {
        if !runtime_dirs.iter().any(|have| have == &dir) {
            runtime_dirs.push(dir);
        }
    }
    export_rpath(&runtime_dirs);
    if env::var("CARGO_CFG_TARGET_ENV").ok().as_deref() != Some("msvc") {
        for dir in &runtime_dirs {
            println!("cargo:rustc-link-arg=-Wl,-rpath,{}", dir.display());
        }
    }
    export_include(&[root.join("include"), generated]);
    features
}

#[cfg(feature = "bundled")]
fn add_cxx_lib_search(compiler: &cc::Tool) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for name in [
        "libstdc++.so",
        "libstdc++.dylib",
        "libc++.so",
        "libc++.dylib",
        "libgomp.so",
        "libgomp.dylib",
        "libomp.so",
        "libomp.dylib",
    ] {
        let mut cmd = compiler.to_command();
        let Ok(output) = cmd.arg(format!("-print-file-name={name}")).output() else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let path = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
        if !path.is_file() {
            continue;
        }
        let Some(dir) = path.parent() else {
            continue;
        };
        if dir.as_os_str().is_empty() || dirs.iter().any(|have| have.as_path() == dir) {
            continue;
        }
        println!("cargo:rustc-link-search=native={}", dir.display());
        dirs.push(dir.to_path_buf());
    }
    dirs
}

#[cfg(feature = "bundled")]
fn openmp_link_name(compiler: &cc::Tool) -> &'static str {
    // Debian and Ubuntu clang drive libgomp. The driver -### line names the
    // library actually linked; is_like_clang() does not.
    if env::var("CARGO_CFG_TARGET_OS").ok().as_deref() != Some("windows") {
        let mut cmd = compiler.to_command();
        // The probe runs on the host, so the null device follows the host OS
        // even when the crate is cross-compiled.
        let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
        if let Ok(out) = cmd.args(["-fopenmp", "-###", "-x", "c++", null]).output() {
            let text = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            let has = |flag: &str| {
                text.split_whitespace()
                    .any(|word| word.trim_matches('"') == flag)
            };
            if has("-lgomp") {
                return "gomp";
            }
            if has("-lomp") {
                return "omp";
            }
        }
    }
    if compiler.is_like_clang() {
        "omp"
    } else {
        "gomp"
    }
}
