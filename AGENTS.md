# Agent instructions

Read [README.md](README.md) and the [specification](specs/README.md) of what you change. The ecosystem crates are path
dependencies: clone `pcb-viewer-rust`, `rusty-components`, `kicad-tools-rust`, `altium-tools-rust`,
`footprint-tools-rust` and `schematic-tools-rust` next to this repository, on the branch of the same name or `dev`, and do not edit them from here.

Before every commit, all of these pass ([CI](.github/workflows/ci.yml) runs them too):

```sh
cargo fmt --all --check
python3 scripts/check-slop.py
python3 scripts/check-packages.py
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps
```

- Follow the [code quality rules](https://github.com/FlamboyantEngineer/pcb-viewer-rust/blob/dev/docs/code-quality.md).
  Never weaken a lint or skip a test.
- The parts match their references in `crates/*/tests`. Change a reference only when the copper is meant to change, and
  say so in the commit.
- A generator is a crate with a type for its values, a function that makes the part and an implementation of
  `ecad_generate::Generator`. Nothing panics on a value: refuse it with a diagnostic that names the parameter.
- Every generator is in the lab (`GENERATORS` in `crates/copper-lab/src/lib.rs`).
- Copper has nets, and the ends of a conductor are a net tie. Check a new kind of part with KiCad's design rule check.
- A behaviour change updates its specification and its tests, which name the requirement.
