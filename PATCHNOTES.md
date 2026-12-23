# Tokenade — what's new
## Unreleased
- On macOS, the npm installer and the self-update no longer remove the `com.apple.quarantine` attribute from the Tokenade binary, and no longer re-sign it when its signature does not verify. They use the binary exactly as released: the release workflow now checks the Apple Silicon build's signature, the SHA-256 in the signed manifest proves you got those bytes, and a binary that cannot start is still refused before it replaces yours. Antivirus engines flag an installer that edits quarantine or signs what it downloaded, because that is how macOS malware gets past Gatekeeper, and a file Tokenade downloads itself never carried the attribute anyway.
- `tokenade.exe` now carries version information (product, description, version, licence), visible in its Properties → Details tab. An executable without it is one of the signals machine-learning antivirus engines weigh against a file.
- Every release binary and archive now has a GitHub build attestation: `gh attestation verify <file> -R pi-infected/tokenade` proves the file was built by the release workflow from this repository, which is also what an antivirus vendor can check when reviewing a detection. The npm packages contain the same bytes.
## 2.0.20
- `tokenade healthcheck` now sees the Antigravity CLI hook in `~/.gemini/config/hooks.json`. On a machine where Antigravity was the only agent with hooks, it said "no tokenade hooks in any agent config" while the command rewrite was working, and checked neither the binary path in that hook nor whether it matched the other agents'. `tokenade upgrade` now also repairs that path when the binary has moved (a new Homebrew or npm prefix), as it already did for the other agents (#25).
## 2.0.19
- Tokenade no longer starts an endless chain of `tokenade upgrade --auto-background` processes when its state folder (`~/.tokenade`) cannot be written, as in some agent sandboxes. The daily update check could not record that it had run, and each check started the next one, even with `tokenade upgrade --off` set outside the sandbox. A check now never starts another one, and none starts at all when Tokenade cannot record it. The daily disk cleanup had the same flaw and is fixed the same way (#24).
- The npm packages are published again, and each one now carries a provenance attestation that ties it to the GitHub Actions run that built it from this repository: `npm audit signatures` checks it. Publishing uses npm trusted publishing, with no long-lived token left to expire or leak. 2.0.16 to 2.0.18 never reached npm, which stayed at 2.0.15; the self-update from GitHub was not affected (#17).
## 2.0.18
- Tokenade writes its instructions into your agents' rules files (`~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`, a project's `AGENTS.md`, …) only once you have run `tokenade install`. Until now any run wrote them, even `tokenade --version`, so a plain `npm install tokenade` was enough to change those files, and they could come back after `tokenade uninstall` if another copy of the binary was still running. Once installed, nothing changes: a missing or outdated block is still repaired on its own. If you only ever ran `npm install`, run `tokenade install` to keep them up to date.
- `~/.claude/CLAUDE.md` no longer loses the Tokenade block, and no longer grows by about 1 KB per session, when a second file Claude Code loads also carries that block (two Claude profiles with `CLAUDE_CONFIG_DIR`, for example). The session-start cleanup of duplicated lines emptied the block line by line, markers included, and the next session added it again. The cleanup now leaves Tokenade's own block alone and still removes your own duplicated lines.
- `tokenade install --only grok` writes Grok's own rules file. It wrote Claude Code's `~/.claude/CLAUDE.md`, which Grok also reads, although the install had left Claude Code out. When Claude's file already carries the block, Grok reads it there and nothing is written.
- `tokenade install --only <agent>` no longer refreshes the rules files of the agents covered by the previous install just before it narrows to the chosen one.
- A refused `tokenade install --only <agent>` (a typo, or an agent that is not on the machine) no longer leaves the machine marked as installed, which let the next session repair an install that never happened.
- `tokenade healthcheck` no longer says Claude Code has not trusted a folder that it has trusted. On Windows, Claude Code records the folder as `D:/Work` and the check only recognised `D:\Work`. With `CLAUDE_CONFIG_DIR` set, the check read `~/.claude.json` instead of `$CLAUDE_CONFIG_DIR/.claude.json`, the file Claude Code actually uses, which could also hide a folder that really was not trusted (#22).
- The daily background update now checks your choice again just before it downloads anything. A `tokenade upgrade --off` (or `TOKENADE_NO_AUTO_UPDATE=1`) that came after the check had started is now honoured instead of being overtaken by an update already under way.
- `tokenade install` now asks whether Tokenade should keep itself up to date, once, when it runs in a terminal and you have never answered: "Keep Tokenade up to date automatically? [Y/n]". Enter keeps the daily update on; `n` turns it off. An install run by an agent, with no one at the screen, asks nothing, keeps updates on and prints how to turn them off. `--auto-update` / `--no-auto-update` answer up front, and `tokenade upgrade --on` / `--off` change the answer later. Until now updates were on with no question, and you had to know the opt-out existed (#17).
- Reading `.docx`, `.xlsx`, `.pptx`, `.epub` and other zip-based documents now uses `zip` 9 and `calamine` 0.40, which fix published vulnerabilities in the archive reader (RUSTSEC-2026-0367, -0368, -0369, -0429, -0436). The new reader also refuses an archive entry that expands past the size it declares, on top of Tokenade's own decompression budget.
- Dependencies with published advisories or withdrawn versions updated: `tokio` (an unsound constructor), `quinn-proto`, `cookie`, `url`, `chacha20`, `pin-project-lite`, `spin`.
- All dependencies refreshed to their latest compatible versions, which picks up the published fixes for `rustls`, `rustls-webpki`, `h2`, `libsqlite3-sys`, `zstd`, `crossbeam-epoch`, `curve25519-dalek`, `quinn-udp`, `rustix`, `lru` and others.
- The bundled SQLite moves to a fixed version (`rusqlite` 0.44, `libsqlite3-sys` 0.41, RUSTSEC-2026-0459). The binary also stops carrying four libraries it never needed (`atomic-polyfill`, `heapless`, `indicatif`, `number_prefix`), two of them unmaintained.
- The release workflow no longer lets a cache be restored into the build that publishes signed binaries.
- Setting a store override such as `TOKENADE_DEDUP_DB`, `TOKENADE_FOLD_STORE_DB`, `TOKENADE_FILE_SEARCH_DB`, `TOKENADE_STYLE_PATH`, `TOKENADE_READ_TEMP_DIR` or `TOKENADE_WEBFETCH_CACHE_DIR` to `1`, or to an empty value, no longer creates a file named `1` (or an unnamed path) in the current folder: the value is ignored and the store stays under `~/.tokenade`, as the other path variables already did. Number settings such as `TOKENADE_READ_RECENCY_SECS` now also accept surrounding spaces, and log a value they cannot read instead of ignoring it silently.
- `host` output with more than 200 answers now says how many it left out (`… N more answer(s) elided`), as `dig` and `nslookup` output already did; the count stopped at the 200 shown.
- A web page that shows an escaped entity (`&lt;br&gt;` written as `&amp;lt;br&amp;gt;`, as in any HTML tutorial) now reads as the page shows it; it used to be decoded twice and reached the agent as `<br>`. A numeric reference to a code point that does not exist is now kept instead of silently dropped, and documents decode named entities such as `&eacute;` the same way web pages do.
- `npm`, `pnpm`, `yarn` and `bun` output no longer leaves `8;;https://…` debris where the tool printed a clickable terminal link.
- `tokenade healthcheck` no longer crashes when a suspicious hook command is longer than 120 bytes and the cut falls inside an accented character.
- `tokenade install --dry-run` now says « would refresh » for every stale hook, instead of claiming « ✓ refreshed » without writing anything (Claude Code, Codex, Droid, Grok, Copilot) or announcing a new install over an existing Qwen Code hook.
- `tokenade ensure-hooks` no longer says « nothing to repair » right after rewriting the Cursor CLI status line.
- Reading an `ls -laR` listing no longer hides its `ls: cannot open directory …` errors.
- A Rust benchmark whose name is too long for one line (criterion then prints it alone, above its `time:` line) is no longer dropped from the summary.
- The npm package no longer depends on `tar`, which carried a dozen published advisories (links and paths escaping the extraction folder). When npm cannot install the platform package and the installer downloads the binary itself, it now extracts only the `tokenade` binary from the release archive (already checked against the signed manifest), and nothing else the archive could contain. The fixed `tar` would have required Node 22; the package still runs on Node 18 and later.
## 2.0.17
- `tokenade install --only <agent>` now limits everything Tokenade writes to that agent, on this run and on every later self-repair. The hooks were already limited; the rest was not. A Codex-only install still got the Tokenade lesson in the global rule files of every other agent on the machine (`GEMINI.md`, `~/.pi/agent/AGENTS.md`, `~/.factory/AGENTS.md`, Cline rules, Copilot instructions), and it came back after being deleted, even after a plain `tokenade --version`. It also got the other agents' project rule files in each repository (`.hermes.md`, `.github/copilot-instructions.md`, `.cursorrules`, …), the MCP servers in their configs wrapped, the savings ticker in their status line, and the local LLM proxy set up for them after an upgrade. Now each of those is written only for the chosen agent. In a project, `AGENTS.md` is still written, and `CLAUDE.md` only when the chosen agent is Claude Code or T3 Code. Files written for other agents by earlier versions are left in place, not removed (#19).
## 2.0.16
- Windows: opencode, Kilo Code, Cline, Pi and OpenClaw no longer flash a console window on every tool call. Their bridge started each per-call tick as a detached process, and Windows gives a detached process a console of its own that `windowsHide` does not hide. On Windows the tick now shares the agent's hidden console, and every other call the bridges make hides its window too (#18).
- The bridges, hooks and status line of an npm install now call the Tokenade binary directly. They were given the path of npm's launcher instead, which starts Node, which starts Tokenade: a Node start on every call, and on Windows a `cmd.exe` and a `node.exe` as well. The path is corrected at the next self-heal (#18).
## 2.0.15
- Windows: `tokenade execute --lang node` runs again. Scripts get a scrubbed environment, and on Windows it left out `SystemRoot`, without which Node aborts before running anything (`Assertion failed: ncrypto::CSPRNG(nullptr, 0)`, exit 134). The Windows system variables are now passed through: `SystemRoot`, `SystemDrive`, `WINDIR`, `PATHEXT`, `COMSPEC`, `TEMP`, `TMP`, and `USERPROFILE`, `USERNAME`, `APPDATA`, `LOCALAPPDATA`, which are what `HOME` and `USER` are on Linux and macOS, so a Python package installed with `pip install --user` is found too. None of them holds a credential; API keys and tokens stay out (#16).

## 2.0.14
- `tokenade search` keeps Brave in rotation. Brave answers a burst of searches with a "captcha" that is really a proof of work a browser solves on its own, with nobody clicking anything. Tokenade took it for a wall and left Brave out for an hour each time. It now solves it in about a third of a second, gets 30 single-use tokens in return, and keeps searching.
- A search engine that keeps failing while the others answer is now left out for a day, instead of being tried again every few minutes to an hour. One of them had failed 231 times in a row. Any success, or the day-long pause itself, restarts the count. If no engine answers at all (no network, for example), no engine is left out for the day.

## 2.0.13
- `~/.claude/CLAUDE.md` and the other rules files lose the copies of the Tokenade lesson that upgrades before 2.0.4 left outside its markers, one per upgrade. They were never removed, so an old install could carry a dozen of them: about 15 KB, or ~4k tokens loaded into every session and every subagent. A paragraph outside the markers goes only when every line of it is word for word a line of the lesson. A heading goes only when it is one of ours and nothing of yours is left under it, so a `## Commands` section you wrote yourself, with or without a body, stays (#7).

## 2.0.12
- Windows: Cursor and Antigravity commands run again. Their shell is PowerShell, and the rewritten command started with the quoted path of `tokenade.exe`, which PowerShell reads as a string rather than a program to call (`Unexpected token 'wrap'`), so the agent's command never ran. The rewrite now calls the binary with PowerShell's `&` operator, the form already used for Claude Code's PowerShell tool; Cursor's cached re-run of an unchanged command gets the same fix (#14).

## 2.0.11
- A third-party MCP result longer than 4 KB with an accented letter or an emoji right at the 4 KB mark is compacted again. The check for screenshot captures cut the text in the middle of that character and panicked, so the hook gave up and the result went through whole. The post dates `tokenade web` reads from Mastodon, Bluesky, Lemmy and Hacker News are cut the same safe way.
- Dashboard: a project in a directory whose name only starts like your home directory (`/home/al2/x` when home is `/home/al`) is no longer shown as `~2/x`.

## 2.0.10
- Folding a Claude Code transcript (before a compaction, at session start for idle sessions, on resume, `tokenade compact-sessions`) no longer loses the lines the session appends while it runs. The transcript was rewritten as a temp copy renamed over the original, so every line written between the read and the rename was dropped, and the file got a new identity. Each fold now overwrites its own line in place, and only if that line is still the one that was read; everything else, including the file's identity and any trailing newline, is left as it was. On Windows this also ends the `Access is denied` rename failures that left a `.jsonl.tokenade-tmp` copy behind (#12).
- `TOKENADE_NO_PRECOMPACT_MASK=1` turns off the fold that runs right before Claude Code compacts a session, on its own. `TOKENADE_NO_SESSION_COMPACT` still covers the session-start trims (#12).

## 2.0.9
- `tokenade uninstall` no longer reports `couldn't fully delete ~/.tokenade (Directory not empty)` when a hook or background write drops a file there while it is being deleted; it sweeps the directory again (a few times at most) before giving up.

## 2.0.8
- `tokenade search` now tells the agent to use its native web search as soon as the engines refuse a search (bot challenge, 403, timeout), not only once every engine is already paused. Until now the first search to hit that wall answered `no usable results` and nothing else, so an agent searching hard could stall or conclude the web had nothing. The Claude Code `WebSearch` hook already handed those searches back to the native tool.
- The Claude Code status line Tokenade installs now quotes the `tokenade` path the way its hooks do. On Windows Claude Code runs the status line through Git Bash, which stripped the backslashes of the unquoted path (`C:Users…tokenade: command not found`) and left the bar empty; on any system a path with a space broke it too. Existing entries are rewritten on the next self-heal, and a wrapped status line is carried over (#10).

## 2.0.7
- Windows: a status line Tokenade wraps (`tokenade statusline --wrap-b64`) runs again when its command quotes a path, such as `node "d:\x\statusline.mjs"`. It was run through `cmd /C` with Rust's argument quoting, which cmd does not parse, so nothing ran and only the ticker showed. The command now runs through Git Bash, as Claude Code runs it, or through `cmd` with the line passed verbatim when Git Bash is missing. `tokenade wrap --shell cmd` had the same quoting bug and is fixed too (#10).
- A wrapped status line that fails with no output now shows `⚠ status line `…` failed: <first stderr line>` instead of disappearing.
- Git Bash is found the way Claude Code finds it: `CLAUDE_CODE_GIT_BASH_PATH`, then the Git whose `git.exe` is on PATH, then the default and per-user install directories.

## 2.0.6
- Claude Code: `git` works again in subagents isolated in a worktree (`.claude/worktrees/…`). Claude Code refuses a command where git is an argument of another program, which `tokenade wrap 'git …'` was. There, a plain git command now runs as written and its output is piped into `tokenade filter`, so it is still compacted; a chain or pipe that involves git runs unwrapped (#8).
- The SessionStart `CLAUDE.md` dedup no longer compares a file with itself when two cascade paths lead to it (a symlinked `$CLAUDE_CONFIG_DIR/CLAUDE.md`, a dotfile repo, a symlinked project), which stripped every user line but the headings. Files are now identified by their real path. `audit-claude-md --compress` also writes through a symlink instead of replacing it with a copy (#9).

## 2.0.5
- opencode 2: the plugin bridge now resets the savings ledger on the 2.x compaction event (`session.compaction.ended`, `event.data.sessionID`) and folds a structured shell `output` when the host's `result.content` is empty. Both were silent no-ops: the bridge listened for 1.x's removed `session.compacted` event, and accepted only a string `output`.

## 2.0.4
- A repeated `Read` of an unchanged file, and any `Read` Tokenade shrinks to a head slice, now gets its note or compacted view delivered. It was staged under the line limit the agent asked for, while the delivery hook looks it up under the shortened one, so the agent got the first 20 lines and nothing else (#6).
- The rules file scaffold only touches what a marker proves is Tokenade's: the `<!-- tokenade-scaffold -->` block, the `<!-- tokenade:start -->` fence, and the intro of a file Tokenade created. Sections titled `## Commands`, `## Project rules`, `## Engineering principles` or `## Codebase exploration` in your `CLAUDE.md` / `AGENTS.md` are no longer removed (#7). Leftovers from 1.x outside those markers are no longer cleaned up automatically.
- opencode 2: the plugin bridge loads again (opencode 2 expects an object default export), and folding keeps a shell result's structured `output` and its exit notice intact (#1).

## 2.0.3
- After a successful `tokenade install` (or, if that run was not in a terminal, the first `tokenade dashboard` with saved tokens to show), one line says Tokenade is open source and links the GitHub repository. Shown once per machine, never when stdout is not a terminal or under CI, and `TOKENADE_NO_STAR_INVITE=1` turns it off. It makes no network call.

## 2.0.2
- `tokenade gain` no longer prints a `metered:` line (and `gain --json` no longer has `operations_as_metered` / `saved_as_metered`): they described the metering of the former paid service.
- `tokenade read` with a relative path from a subdirectory of a git repository now recognises the repository, so a source file you are about to edit comes back unchanged instead of with its comments stripped.
- `tokenade read --help` now describes what happens to source code: unchanged when it is likely to be edited (inside a git repository, under ~20k tokens), comments stripped for other source files over 3 KB, `TOKENADE_NO_CODE_STRIP=1` to turn the stripping off.
- `tokenade expand-fold --help` shows its own help instead of the `expand-ref` one, and `expand-fold <template_id> --max N` no longer reads `N` as the content hash.
- Help texts and the one-time open-source notice trimmed.

## 2.0.1
- The 1.x → 2.0 cleanup now also removes `last-report.zip` (the support bundle of the removed `tokenade report`, which held a copy of agent transcripts) and a stray `reporter.lock`, including on machines already migrated to 2.0.0.


## 2.0.0
- **Tokenade is open source** (MIT OR Apache-2.0). No account, no login, no licence key, no trial, no quota: every feature works out of the box.
- **No telemetry.** Nothing is sent anywhere; your savings ledger and dashboard stay on your machine. The only network calls left are the ones you ask for (web fetch/search) and the daily signed update check, which now reads GitHub Releases (`TOKENADE_NO_AUTO_UPDATE=1` turns it off).
- `tokenade login`, `activate` and `report` are gone. On first run, leftover licence and usage-report files under `~/.tokenade` are removed once; your savings history is kept.


## Earlier releases
Release notes for 1.x and before: https://tokenade.net/en/docs/changelog
