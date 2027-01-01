# Low-level Rust bindings for d-SEAMS (`dseams-sys`)

Raw Foreign Function Interface (FFI) declarations for the [d-SEAMS](https://dseams.info) C API
(`include/seams.h` in seams-core). Most callers use the safe
[`dseams`](https://crates.io/crates/dseams) crate instead.

The crates.io name `seams` belongs to an unrelated project, so the
packages are `dseams-sys` and `dseams`. The library names are unchanged:
this crate is `seams_sys`.

```bash
cargo add dseams-sys --features bundled
```

```rust
use std::ffi::CStr;

fn main() {
    let text = unsafe { CStr::from_ptr(seams_sys::seams_version_string()) };
    println!("libseams {}", text.to_str().unwrap());
    assert_eq!(seams_sys::SEAMS_OK, 0);
}
```

<!-- [[[cog import dseams_version as v; cog.outl(f'```text\nlibseams {v.VERSION}\n```')]]] -->
```text
libseams 2.20.4
```
<!-- [[[end]]] -->

## How libseams is found

The declarations are generated from `seams.h` ahead of time, so building
links the library without needing headers or libclang. The build script uses the
first of these that applies:

1. `SEAMS_LIBDIR` is set (`SEAMS_LIB_DIR` also works): link the shared
   `libseams` in that directory, which is the `src` directory of a meson
   build tree or the library directory of an install prefix.
   `SEAMS_INCLUDE`, a path list, optionally names the header directories,
   and the build then checks the version in `seams_version.h`.
2. Feature `bundled`: the `cc` crate compiles the C API, analyses, and Eigen
   3.4.0 from package sources. This build needs Rust 1.91.1 (for linkcell
   0.11.0) and a C++20 compiler with OpenMP (GCC 11 or newer) on x86_64 (the
   shell classifier uses AVX2). The bundled engine reads LAMMPS dumps and
   Cartesian coordinate (XYZ) files, and pkg-config enables chemfiles 0.10
   and readcon-core 0.19+ when installed.
3. Otherwise the pkg-config module `seams`, at least 2.14.0 and below 3.0.0
   (set `PKG_CONFIG_PATH` to the directory that contains `seams.pc`). The
   installed library keeps every reader it was built with, including `.con`
   and chemfiles.

A `seams_version.h` from another major release or from a minor release older
than 2.14 stops the build. A shared library must also be visible to the
loader when a program runs, through `LD_LIBRARY_PATH` or an rpath. The
bundled build links statically and needs neither.

The [link how-to](https://rust.dseams.info/user-guide/link.html) has the
commands, including how to build `libseams` from seams-core.

## License

The crate and d-SEAMS use the Massachusetts Institute of Technology (MIT) license. The bundled Eigen is MPL-2.0, with
`AlignedBox.h` under BSD-3-Clause and `BFloat16.h` under Apache-2.0. The
texts are in `vendor/eigen/`.
