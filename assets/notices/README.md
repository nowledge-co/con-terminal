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
