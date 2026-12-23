# Changelog

All notable changes to `dseams-sys` and `dseams` are documented in this file.

The format is [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
The crate version follows the seams-core release whose C API it binds.

Unreleased notes live in [`newsfragments/`](newsfragments/) and are assembled
by [towncrier](https://towncrier.readthedocs.io/).

<!-- towncrier release notes start -->

## [2.20.1] - 2026-12-23

### Changed

- The bundled engine is seams-core 2.20.1, which takes linkcell 0.8.8. No
  result changes. The
  [engine changelog](https://github.com/d-SEAMS/seams-core/blob/v2.20.1/CHANGELOG.md)
  lists what is new.

### Fixed

- `CITATION.cff` and `codemeta.json` name the day of the release.


## [2.20.0] - 2026-12-22

### Changed

- The bundled engine is seams-core 2.20.0. Two atoms are neighbours when
  their nearest images are strictly closer than the cutoff, and a pair
  within rounding of the cutoff is settled exactly from the stored
  coordinates. The list no longer depends on the box origin, the atom order
  or the number of threads. The
  [engine changelog](https://github.com/d-SEAMS/seams-core/blob/v2.20.0/CHANGELOG.md)
  lists the corrections to the gyration volume, RDF bins, Steinhardt orders,
  SOAP and ion shells.


## [2.19.0] - 2026-12-19

### Changed

- The bundled engine links rgsafemath-capi 0.9.0, with headers checked
  against the same release. Bundled builds require Rust 1.89. Linking an
  installed engine still supports Rust 1.85.


## [2.18.8] - 2026-12-19

### Changed

- Pin `seams-core` v2.18.8 (with `rgsafemath` v0.8.0 and `linkcell` v0.8.7) and bump the optional bundled `linkcell` crate dependency to `=0.8.7`; harden `dseams-sys/build.rs` pkg-config, `meson-private`, and `meson-uninstalled` probing, the `dseams-sys/gen_sys.py` parser, and `dseams-sys/vendor.py` archive handling.


## [2.18.7] - 2026-12-19

### Changed

- Pin `seams-core` v2.18.7 (which pins `rgsafemath` v0.7.0, replaces `long double` ring-weight accumulation with 106-bit double-double arithmetic, and disables FP contraction across ring-count, smooth-CV, and Ozaki translation units for cross-architecture bit-for-bit parity), wire `codemeta.json` into `ci/version/files.txt`, and add a fresh-subprocess CHILL+ test verifying `SEAMS_PRODUCT=ozaki-ii` with `SEAMS_SUM=repro` matches default `fp64`/`left` labels bit-for-bit.


## [2.18.5] - 2026-12-17


### Changed

- Pin `seams-core` v2.18.5 (avoiding `seams_path_nframes` PLT interposition in `bindings/cxx/seams_lang.cpp`) and restore the v2.18.2 and v2.18.4 release notes in `CHANGELOG.md` after removing the stray `changelog.d/` fragments.


## [2.18.4] - 2026-12-17

### Changed

- Pin `seams-core` v2.18.4 (with optional `rgsafemath` v0.6.0 backend and `linkcell` v0.8.6) and prefer crates.io OIDC trusted publishing over legacy tokens in the publish workflow.


## [2.18.2] - 2026-12-17

### Changed

- Pin `seams-core` v2.18.2 (optional `rgsafemath` v0.5.3 compensated/Ozaki-II/reproducible backend, `linkcell` v0.8.6), update bundled `dseams-sys` C ABI and sources, and harmonize TurtleTech repository standards.


## [2.16.4] - 2026-12-08

### Changed

- Migrated Sphinx documentation to Org-mode only and bumped seams-core lockstep to `v2.16.4`.


## [2.16.3] - 2026-12-05

### Added

- Expose directed hydrogen-bond geometry and a safe native lifetime accumulator with continuous, intermittent and decay-fit results, with a runnable Rust tutorial.


## [2.16.2] - 2026-12-05

### Changed

- Build against d-SEAMS 2.16.2, including the lower-memory dense ring census and summed smooth ring counts.

### Fixed

- Clarify `cargo add dseams --features bundled` versus linking an installed `libseams` in `development.md`, and fix the Lechner-Dellago `q6-bar` definition and equations in `nucleation.md` and rustdoc.


## [2.16.1] - 2026-12-03


### Added

- Add `Rings::from_csr` for primitive rings in an existing bond graph.
- Add a Rust tutorial for partial radial distributions and first-shell coordination.
- Expose periodic Voronoi volumes, surface areas, and image-resolved faces in Rust, with a worked example for a periodic cube.
- Teach hydrogen-bond counting in Rust with a runnable water-dimer example.

### Changed

- Clarify the hydrogen-bond angle and how a frame's pair count relates to trajectory survival fractions.

### Fixed

- Link the LinkCell exception implementation into the bundled engine.


## [2.16.0] - 2026-12-02

### Changed

- Bundle the matching d-SEAMS engine and LinkCell release, including the periodic Voronoi implementation.


## [2.15.0] - 2026-11-30

### Changed

- Link to libseams 2.15.0 and expose its C declarations through dseams-sys.

### Fixed

- The `dseams-sys` build script reruns when `DOCS_RS` changes, so a docs.rs build does not leave an empty link script for a later build in the same target directory.


## [2.14.2] - 2026-11-24

### Added

- The book and the rustdoc pages are published at https://rust.dseams.info/ from every push to `main`. The README links the site, docs.rs, the engine book's Rust page and the Rust recording.
- The bundled engine detects chemfiles and readcon-core through pkg-config, exposes reader feature queries, and tests real CON, PDB and GRO reads.
- The raw Rust bindings expose the C API for tetrahedral order, local structure index, ring winding, directed hydrogen bonds, and trajectory correlation functions.

### Changed

- The book and the READMEs start from `cargo add dseams --features bundled`, which needs no separate libseams. The tutorials run on the shipped dumps or on frames built in code, and `docs/check_examples.py` compiles and runs every Rust program in them and compares the printed output.
- The bundled Rust build uses Linkcell for neighbour lists. Its C and C++ headers come from the same crate version that Cargo links.
- The documentation is a book with a getting started, a user guide, a rustdoc API reference, and a page on building from source. The ice Ih, cage, ring, interface, brine, and nucleation pages include the matching d-SEAMS recordings.
- The documentation site moves to https://rust.dseams.info/.


## [2.14.1] - 2026-11-18

### Changed

- `dseams` and `dseams-sys` now bind seams-core v2.14.1, including the sources generated for the optional bundled build.

## [2.14.0] - 2026-11-17

### Added

- The Rust crates live in their own repository, d-SEAMS/dseams-rs, and CI builds seams-core at the tag named in `seams-core.env` to test them.
- The `minimal`, `ice_ih` and `lang_tasks` examples read dumps shipped in `dseams/tests/data`, and `cargo test --examples` checks the lines they print.
- `dseams-sys` declares `seams_rings_chordless`, the chordless cycles of one size in a neighbour graph, and the `bundled` build compiles the seams-core sources it needs.

### Changed

- `dseams-sys` links an installed libseams by default: `SEAMS_LIBDIR` (with `SEAMS_INCLUDE`), then the `seams` pkg-config module within 2.14 <= v < 3. The opt-in `bundled` feature compiles one from the pinned seams-core sources and replaces both the old default bundled build and the `system` feature.

### Fixed

- The `bundled` build adds the C++ compiler's library directory to the link line, so rustc's linker finds `libstdc++` and `libgomp`.
