<p align="center"><img src="src-tauri/icons/128x128@2x.png" width="128" alt=""></p>

<h1 align="center">Codeleaf</h1>

<p align="center">A small, native code editor for macOS that opens one file at a time.<br>No project, no sidebar, no setup. A sibling of <a href="https://github.com/mmmikael/mdviewer">MDViewer</a>.</p>

- **One file, one window** (or native tab). Open from Finder, drag and drop, or File ▸ Open Recent.
- **Syntax highlighting** for over 100 languages, picked from the file name or `#!` line.
- **Format Document** (⌥⇧F), or on every save with Edit ▸ Format on Save.
- **Find and replace**, go to line, folding, multiple cursors, comment toggling.
- **Careful with your files.** Asks before closing or quitting with unsaved changes, never overwrites changes made by another program unasked, and keeps line endings and byte order marks.

## From the terminal

`bin/cl` opens files in Codeleaf, creating any that don't exist yet. Link it into a folder on your `PATH`:

```bash
ln -s "$PWD/bin/cl" ~/.local/bin/cl
```

Then: `cl main.rs`, `cl a.ts b.ts`, or just `cl`.

## Formatting

| Languages | Formatter |
| --- | --- |
| JavaScript, TypeScript, JSX, TSX, JSON, CSS, SCSS, Less, HTML, Vue, Svelte, Markdown, YAML | Prettier (built in) |
| Rust | `rustfmt` |
| Go | `gofmt` |
| Python | `ruff`, else `black` |
| Shell | `shfmt` |
| C, C++, Objective-C, Java, C#, Protobuf | `clang-format` |
| Swift | `swift-format` (comes with Xcode 16) |

All but Prettier have to be installed on your Mac.

Prettier uses the nearest `.prettierrc`, `.prettierrc.json` or `package.json` if it's JSON, but ignores `plugins` and `overrides` in it. `.editorconfig`, YAML and JavaScript configuration aren't supported. Without a configuration it keeps the file's own indentation.

## Development

Needs Rust 1.89+, Node 22+, pnpm and the Xcode command line tools.

```bash
pnpm install
pnpm tauri dev
```

To open a file right away: `pnpm tauri dev -- -- path/to/file.ts`. Most UI work can be done in a browser at <http://127.0.0.1:1430/?file=messy.ts> while `pnpm dev` runs (see `src/dev/mockTauri.ts`).

```bash
pnpm lint && pnpm test && cargo test --manifest-path src-tauri/Cargo.toml
```

`pnpm tauri build` makes the app and a DMG in `src-tauri/target/release/bundle`, signed for this Mac only.

`Cargo.lock` holds the `tauri-*` helper crates at versions that match Tauri 2.11; a plain `cargo update` moves them to ones it doesn't compile with.

## License

[MIT](LICENSE)
