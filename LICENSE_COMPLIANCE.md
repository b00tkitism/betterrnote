# License Compliance

- **Project license:** GPL-3.0-or-later (inherited from Rnote). All new code is under the same license.
- **Dependency policy:** `deny.toml` (cargo-deny) is kept from upstream. No new crate dependencies have been added so far.
- **Reference application:** Concepts (TopHatch) is proprietary software.
  - Its binaries are examined only to understand behaviour: algorithms, parameters and interaction semantics (see `docs/reference/concepts-engine.md`).
  - No code, shaders, brush data, colour libraries, icons, artwork, object libraries or text from Concepts are copied.
  - Every implementation is written independently. Named colour collections, brush packs and object packs will be original work.
  - Concepts file-format compatibility is out of scope unless it is independently verified, and is treated as a separate research task.
- **Build-environment tools** (MSYS2 and its packages) are used to build, not shipped as part of the source. A Windows installer would bundle GTK and related LGPL libraries, which are dynamically linked, the same as upstream Rnote's installer.
