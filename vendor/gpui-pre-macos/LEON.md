# gpui-pre-macos, vendored for Leon

This folder is the published crate [`gpui-pre-macos` 0.3.15](https://crates.io/crates/gpui-pre-macos/0.3.15)
(GPUI's macOS platform, the same Zed snapshot as `gpui-pre`), copied
unchanged from the crates.io registry, with **two lines changed and one
added**. Its licence is Apache-2.0 (`LICENSE-APACHE`, kept as published).
It is not one of Leon's crates: the workspace excludes it (`exclude` in
the root `Cargo.toml`), so `cargo fmt`, clippy, the layer check and
Leon's lints never touch it.

The root `Cargo.toml` points Cargo at it:

```toml
[patch.crates-io]
gpui-pre-macos = { path = "vendor/gpui-pre-macos" }
```

so `gpui-pre-platform`, which Leon's `leon-ui` uses, builds this copy on
macOS. Other platforms never build it.

## Why

The maintainer's decision of 2026-12-05, after the ergonomics review.
Delete flow and Remove project ask with the system's dialog
(`confirm` in `crates/leon-ui/src/row_menu.rs`: Cancel, then the
destructive button). Upstream's `prompt` gives Cancel the Escape key but
puts the keyboard focus on the last button that is not Cancel, here
"Delete". With macOS's keyboard navigation (Full Keyboard Access) on,
Space presses the focused button, so Space deleted the flow. No button
order avoids it: upstream picks the last non-Cancel button whenever it is
not the first one. With the change, the focus starts on Cancel whenever
the dialog has one, so neither Space nor Escape confirms a destructive
answer; prompts without a Cancel button keep upstream's rule.

## The change

In `src/window.rs`, `fn prompt`, marked `LEON PATCH (2026-12-05)`:

```diff
             .map(|(ix, _)| ix)
             .filter(|&ix| ix > 0);
+        // LEON PATCH (2026-12-05): the keyboard focus starts on Cancel when there is one (LEON.md).
+        let initial_focus_ix = answers.iter().position(PromptButton::is_cancel).or(initial_focus_ix);
 
 ...
                     button.setKeyEquivalent(&key);
                 }
-            } else if Some(ix) == initial_focus_ix {
+            }
+            // LEON PATCH (2026-12-05): was `} else if`, so Cancel can take the focus too.
+            if Some(ix) == initial_focus_ix {
                 initial_focus_button = Some(button);
             }
```

Nothing else differs from the published crate but this file, added
(`.cargo-ok`, a marker Cargo writes when it unpacks a crate, is not
copied). Check it with:

```sh
diff -r ~/.cargo/registry/src/index.crates.io-*/gpui-pre-macos-0.3.15 vendor/gpui-pre-macos
```

which must show those lines, `.cargo-ok` and `LEON.md` only.

## Upgrading

This copy moves with GPUI, at the same time as `vendor/gpui-pre`
(`vendor/gpui-pre/LEON.md`), to the same version `X`.

1. Get the published crate into the registry, without the patch in the
   way: comment out its `[patch.crates-io]` entry, run `cargo fetch`, then
   restore the entry.
2. Replace this folder's content with the new crate, keeping this file:

   ```sh
   cp vendor/gpui-pre-macos/LEON.md /tmp/LEON.md
   rm -rf vendor/gpui-pre-macos
   cp -R ~/.cargo/registry/src/index.crates.io-*/gpui-pre-macos-X vendor/gpui-pre-macos
   rm -f vendor/gpui-pre-macos/.cargo-ok
   cp /tmp/LEON.md vendor/gpui-pre-macos/LEON.md
   ```

3. Re-apply the change: in `src/window.rs`, `fn prompt`, add the two
   `LEON PATCH` lines after upstream's `let initial_focus_ix = …;` and
   split the `} else if Some(ix) == initial_focus_ix {` of the button loop
   into `}` and `if …`. If upstream already starts the focus on Cancel,
   drop the patch: remove the `[patch.crates-io]` entry, the `exclude`
   entry and this folder, and its mention in `spec/architecture.md`. If
   `prompt` no longer looks like this, stop and ask.
4. Check it builds (`cargo xtask ci` on macOS), then on a Mac with
   keyboard navigation on (System Settings → Keyboard → Keyboard
   navigation), right-click a flow → Delete flow: Cancel has the focus
   ring, Space and Escape cancel, clicking Delete deletes.
5. Update the version in this file's first line and diff, and in
   `spec/architecture.md`, then run the `diff -r` above against the new
   version.
