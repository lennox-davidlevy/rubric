# Rust server: now or after launch

Written 2026-12-05, before roadmap step 8 (Package for Linux). It answers the question step 8 leaves open: are the compiled Bun server's size and start time bad enough to move the Rust rewrite up from "Later"?

## Recommendation

Ship `bun build --compile` for steps 8 and 9. Rewrite after launch, starting with a shared Rust crate for the pure text code.

Every measured number passes the thresholds below by a wide margin except size, and size is a 38 MB download the writer pays once. The rewrite is 8 ± 2 builder sittings on the code that can lose writing, with two live branches (`catalog`, `local-decision`) still changing `src/`. Nothing a writer would feel improves except the download.

The one open risk is the Mac: signing and notarizing a Bun executable was not tested here. That is the only finding that could change this.

So step 9 starts with a spike, one day at most: compile for `bun-darwin-arm64`, sign it with the JIT entitlements and the hardened runtime, notarize it, and run `rubric lsp` and `rubric build` from it on a Mac. Bun or Rust for the Mac release is decided on its result, before any other Mac work on the server.

## What was measured

Linux x64, Bun 1.4.5, this branch (`catalog` at `ad185d0`), stub resolver, no paid calls. Builds and runs happened in a scratch folder on a patched copy of `src/`; the repo was not changed.

### Does it compile and run

It compiles first try: 187 modules, 0.15 s, no warnings. `vscode-languageserver` and `yaml` bundle without trouble. `rubric new` works as is.

It does not run as is. Inside a compiled binary `import.meta.dir` is `/$bunfs/root`, so everything found relative to the source tree is lost:

| Where | What breaks | Fix |
|---|---|---|
| `src/hugo-config.ts:14` (`CATALOGS`) | `rubric build` and opening any site crash in `loadCatalog` | Find `catalogs/` beside the binary (`dirname(process.execPath)`), with an env override |
| `src/server/bridge.ts:19-20, 95` | `rubric lsp` starts `rubric /$bunfs/cli.ts <site>`; the child takes the path for a site and exits; the editor waits 5 s and gets nothing | Spawn `process.execPath` with no script argument; `cwd` the site, not the repo |
| `src/cli.ts:120-122` | Re-runs itself as `bun <file>` from the repo to find `.env` | Skip when compiled |
| `src/server/harness.ts:736` | Antigravity's gate hook runs `<execPath> gate.ts`, which the compiled CLI reads as a site name | Prefix `BUN_BE_BUN=1` (checked: the binary then runs the script), or write the gate as a shell script |
| `src/local-decider.ts:29-33` | Default worker path points into the repo's `ml/artifacts` | Opt-in already; `RUBRIC_LOCAL_WORKER` overrides. Leave out of the package |
| `src/hugo.ts` | Looks in `RUBRIC_HUGO`, the cache, `PATH`, then downloads | Add "beside the binary" first, so the packaged Hugo is used and nothing is fetched |
| `app/src/lsp.rs:92`, `app/src/sites.rs:624, 921`, `app/src/bin/typing.rs:692` | The app spawns `bun <repo>/src/cli.ts` and finds catalogs in the repo | Spawn the packaged `rubric`; find resources beside the app |

With the first three patched (four changed lines), the compiled binary was checked end to end: two editors sharing one site process over the Unix socket, the real Hugo 0.169.0 serving the page with its CSS (HTTP 200), `rubric build` writing `public/`, and the process stopping by itself after the idle wait.

Two things to know when packaging it:

- `strip` destroys it. The stripped file is plain Bun with the program gone. Arch needs `options=('!strip')`; a `.deb` must exclude it from `dh_strip`.
- It loads `.env` from its working directory by default. With `cwd` the writer's site, a `.env` there would reach the server. Build with dotenv autoload off (`autoloadDotenv: false`); the key comes from `~/.config/rubric/jev.key` (`src/jev.ts`).

### Size

| File | Bytes | xz -9 | zstd -19 |
|---|---|---|---|
| `rubric`, plain | 110,323,888 | 38.2 MB | 41.1 MB |
| `rubric`, `--minify` | 109,811,888 | 38.1 MB | 41.1 MB |
| `rubric`, `--minify --bytecode --format=esm` | 113,772,720 | | 42.8 MB |
| `bun` itself | 107,394,952 | | |

The runtime is 107 MB of it; Rubric's code is 3 to 6 MB. No flag moves this.

The whole package:

| Piece | On disk | zstd -19 |
|---|---|---|
| `rubric` (bytecode build) | 113.8 MB | 42.8 MB |
| `rubric-app`, stripped (57.1 MB before) | 45.7 MB | 14.6 MB |
| `hugo` 0.169.0 | 60.7 MB | 16.5 MB |
| `catalogs/universal/`, tracked files only | 8.2 MB | |
| Total | 226.7 MB | 77.6 MB (`tar.zst`), 70.2 MB (`tar.xz`) |

`catalogs/universal/shots/` is 1.4 GB of untracked screenshots on this machine. The package must be built from tracked files, not the folder.

### Start, typing, memory

Medians of five runs each. "Cold" is from starting `rubric lsp` to the `initialize` answer with no site process running, so it includes starting one. "Warm" is a second editor joining. "Key" is a `didChange` followed by a request, round trip.

| | Cold start | Warm start | Open to diagnostics | Key (median / p95) | Bare process |
|---|---|---|---|---|---|
| `bun src/cli.ts` (today) | 108 ms | 41 ms | 18.8 ms | 0.056 / 0.18 ms | 34 ms |
| Compiled | 79 ms | 26 ms | 17.0 ms | 0.053 / 0.14 ms | 23 ms |
| Compiled, bytecode | 41 ms | 10 ms | 13.4 ms | 0.053 / 0.15 ms | 7.5 ms |

Use the bytecode build: it halves the start for 4 MB.

| Process, idle, one editor | RSS | PSS |
|---|---|---|
| Site process (compiled) | 82 MB | 62 MB |
| `rubric lsp` bridge, one per editor | 50 MB | 30 MB |
| `hugo server`, new site | 80 MB | |

The bridge is 50 MB to pass bytes. See the hybrid below.

### Linux packaging

The server is the easy part in either language. The compiled Bun binary links only glibc (`libc`, `libm`, `libpthread`, `libdl`) and needs glibc 2.17 or later; a musl target exists.

What is hard is the app, and a Rust server does not help with it:

- `rubric-app` built on this machine needs glibc 2.44. It will not start on current Debian or Ubuntu. Step 8 must build it on an old base.
- The web view (`webkit2gtk` and its media plugins) is what an AppImage struggles to carry. A `.deb` and a PKGBUILD can depend on the system's instead.

Layout that works for all three formats: `rubric`, `hugo` and `catalogs/` in one folder (for example `/usr/lib/rubric/`), each found from `dirname(process.execPath)`, with `/usr/bin/rubric` a link for Neovim.

### Mac packaging (not measured)

No Mac was available, and no cross-build was run because it downloads a runtime outside the scratch folder. From Bun's documentation:

- Targets `bun-darwin-arm64` and `bun-darwin-x64` cross-compile from Linux. There is no universal build, so two files or two packages.
- Signing needs an entitlements file granting JIT (`allow-jit`, `allow-unsigned-executable-memory`, `disable-executable-page-protection`, and two more). A Rust server would need none.
- The `.app` holds three executables (`rubric-app`, `rubric`, `hugo`), each signed with the hardened runtime before notarization. Nothing may touch the Bun file after signing.

Whether a notarized Bun executable with those entitlements runs cleanly is what the step 9 spike tests.

## The rewrite

### Scope

15,167 lines in `src/`. `scripts/` (theme, look, bench, probe) stays TypeScript.

| Module | Files | Lines | Port |
|---|---|---|---|
| Core text | `src/core/*` | 2,865 | Easy. Pure functions; `test/fixtures` are language-neutral goldens |
| Site, catalog, themes, parts | `site`, `parts`, `theme`, `hugo-config`, `new-site` | 1,451 | Medium. `parts.ts` and `core/frontmatter.ts` edit YAML in place keeping comments (`parseDocument`); I know of no mature Rust equivalent (not checked against current crates) |
| Hugo, build, publish | `hugo`, `pkg`, `build`, `vercel` | 812 | Easy |
| Deciders | `jev`, `local-decider` | 1,464 | Medium. Jev wording is pinned and must match byte for byte; `local-decider` is still changing on its branch |
| Language server | `server/workspace` (2,652), `main`, `pages`, `frame`, `library`, `themes`, `sample`, `routes`, `files`, `stub` | 5,112 | Hard. Async state per document, debounces, cache, writes. This is where writing is lost |
| Site process | `server/site-process`, `bridge`, `hold` | 696 | Medium. Lifecycle is subtle (start lock, stale socket, moved folder, idle stop, port pairs) but well covered by black-box tests |
| Drafting | `server/harness` (1,389), `draft` | 2,327 | Hard to verify. Five CLI tools, each with its own flags, auth checks and stream format; only a paid draft per tool proves it |
| CLI, watch | `cli`, `watch` | 440 | Easy |

### Tests

`test/` is 10,254 lines in 33 files. About 30 tests (`site-process`, `publish`) start the CLI as a separate process and would run unchanged against a Rust binary, as would `test/nvim.slow.ts` and `app/tests/server.rs`. The other 500 or so import `src/` directly and must be ported to `cargo test` or rewritten to speak the protocol. The fixtures carry over as they are.

### What a writer gains

| | Bun, compiled | Rust (estimated, not built) | Felt |
|---|---|---|---|
| Download | 70 MB | about 32 MB | Once |
| Installed | 227 MB | about 120 MB | No |
| Cold start | 41 ms | under 5 ms | No |
| Key round trip | 0.05 ms | the same order | No |
| Server memory | 132 MB with one bridge | 10 to 20 MB | No, beside Hugo (80 MB) and the web view |
| Mac signing | JIT entitlements | none | No |

What the project gains is one language, and one copy of the logic the app repeats today: `norm_path` and `page_url` (`app/src/links.rs` against `src/core/links.ts`, `src/server/pages.ts`), slugs (`app/src/posts.rs`), front matter (`app/src/post.rs`, `settings.rs`), and reading and rewriting `hugo.toml` (`app/src/sites.rs`).

It does not become one process. The site process outlives any editor and is shared by Neovim and the app, so it stays its own process. Putting the server inside `rubric-app` would give Neovim a 45 MB GUI binary to start. The right shape is a `rubric-core` crate, a small `rubric` binary, and the app linking the crate.

### Cost

8 ± 2 builder sittings, sized like the recent ones (step merges have run 1,800 to 9,000 changed lines): core; site and catalog; Hugo, build and publish; deciders; the language server in two; the site process and CLI; drafting. Then one paid pass (a draft per tool, a bounded Jev check) and a week of David using it.

Risk right before launch is high for what it buys. The server is the part that writes `content/`; the drafting harnesses cannot be proven without money; and `src/` is being changed on two branches now, so every sitting of the port either freezes them or is redone.

## The middle ground

There is no half-ported server: Bun and Rust meet only at a process boundary, and the server is one process. But three steps are separable, and only the first belongs before launch.

1. **Step 8, in its first sitting:** the fixes in the table above, the bytecode build, dotenv autoload off, no strip. About 30 changed lines of TypeScript plus the app's three spawn sites.
2. **Optional, small:** the app connects to the site's socket itself (it already has the client in `app/src/lsp.rs`) and starts `rubric` only when nothing answers. Removes the 50 MB bridge and a process. Neovim keeps `rubric lsp`.
3. **After launch:** start `rubric-core` with `core/links`, front matter, slugs, scan and preprocess, tested against the same fixtures, and replace the app's copies first. The server follows module by module behind the protocol tests, and switches over in one step when it passes them.

## Thresholds

Move the rewrite before launch only if one of these fails.

| Measure | Rewrite now if | Measured |
|---|---|---|
| Compressed package | over 100 MB | 70 MB |
| Cold start to `initialize` | over 300 ms | 41 ms |
| Key round trip | over 1 ms | 0.05 ms |
| Server memory, idle, one editor | over 250 MB | 132 MB (82 MB without the bridge) |
| Fixes needed to run compiled | more than one sitting | about 30 lines |
| Mac: signed, notarized binary runs | no, after the one-day spike | not tested; first task of step 9 |

## Decided by David, 2026-12-05

1. **The download.** 70 MB is fine for launch.
2. **Rewrite timing.** After launch, starting with `rubric-core`, unless the step 9 Mac spike fails.
3. **Linux packages.** A `.deb` and a PKGBUILD first, built on an older glibc base, using the system's WebKitGTK.
4. **The app without the bridge (hybrid 2).** Yes, in step 8's second sitting, if it is small.
5. **Local decider.** Out of the package for now.
