# Desktop runtime notices

The portable update replaces only the app and CLI. Keep these texts available
through `con-cli asset-notices` even on installations without a resource folder.
Refresh each notice from its pinned source when changing that dependency.

| File | Source |
| --- | --- |
| Ghostty.txt | [Ghostty license](https://github.com/wey-gu/ghostty/blob/e3cb632d546a667ddfbb23d0f87484a6e13cc2df/LICENSE) at the embedding and VT revision |
| GPUI.txt | [Apple](https://github.com/wey-gu/zed/blob/94f3f2c80f3e55170d485b228ad8e5107922b90b/crates/gpui_apple/LICENSE-APACHE), [macOS](https://github.com/wey-gu/zed/blob/655ce8bbc10e1f1ef3d1d5bdf5a3405008157792/crates/gpui_macos/LICENSE-APACHE) and [core and Windows](https://github.com/wey-gu/zed/blob/ba843df867dea1927158f9e36354277a7c1aecfc/crates/gpui/LICENSE-APACHE) carry the same text |
| Sparkle.txt | [Sparkle 2.9.6](https://github.com/sparkle-project/Sparkle/blob/2.9.6/LICENSE), including its bundled component notices, for macOS |

The [Cargo inventory](../../scripts/release/dependency_inventory.py) includes
development dependencies. Review shipping artifacts separately when changing
the package contents.

## Rust source and terms

[Rust.txt](Rust.txt) indexes the complete locked external Cargo graph, including
build tools and development packages. It links to exact crates.io releases
and pinned GPUI commits. The shared groups cover MPL-2.0,
Unicode-3.0, CDLA-Permissive-2.0 and bzip2-1.0.6 texts. It also preserves standalone
license files such as the tree-sitter-graphql MIT attribution. For packages
declaring BSD-2-Clause,
BSD-3-Clause, 0BSD, ISC or Zlib as their sole license, it preserves the
individual license files and groups identical texts. This includes build
tools and target-specific packages. Use the Download link on each package
page to obtain its source. Cargo.lock pins the source archive checksums.

After changing the lockfile, run
`python3 scripts/release/dependency_inventory.py` and review additions.
CI compares the embedded file with the locked sources. To review a diff,
run `python3 scripts/release/dependency_inventory.py --print-notices`
and compare its output with `assets/notices/Rust.txt`. Check changes in
copyright, source and terms before accepting them.

The four shared texts come from option-ext 0.2.0 (LICENSE.txt), icu_collections
2.0.0, webpki-roots 1.0.9 and libbz2-rs-sys 0.2.2 (LICENSE). Keep complete
attribution for each distinct text.

For other packages the generator includes root files starting with LICENSE,
LICENCE, COPYING, NOTICE, COPYRIGHT or UNLICENSE. It preserves alternatives
and extra notices, including the nested JavaScript notice in mathjax-svg-rs.
The r-efi archives publish terms and copyright holders in `AUTHORS`.
Preserve these sections and omit the separate personal contact list.
Matching texts share a section after whitespace normalization.

When a published package lacks root terms, check its repository at the exact
commit in Cargo's archived `.cargo_vcs_info.json`. The offline
[upstream index](upstream/index.json) maps each reviewed name and version
to its source URL and the SHA-256 of the saved text (LF, one final newline).
Keep a single copy for identical texts. The checker rejects changed sources,
changed bytes and stale entries. Recheck the upstream terms on upgrades.

For monorepos, use the published revision even if the manifest points to a
branch subdirectory. Add a third field `partial` when the upstream file only
summarizes the applicable terms, as with objc2 and gpu-descriptor.

The final section lists packages with missing or partial terms. Review those sources, nested vendored code and non-Cargo dependencies
separately. Inventory coverage alone does not establish redistribution clearance.
