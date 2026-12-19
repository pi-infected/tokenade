//! **The lesson itself: what the block says, and to whom.**
//!
//! One text, rendered for who READS the file: a reader with a hook has
//! nothing to learn from the section the hook makes useless. Where it goes
//! and when it is rewritten is the rest of `project_scaffold`.

use super::*;

/// Output-brevity + code-minimalism rules. Shared single source of truth,
/// injected in TWO places: the project scaffold below (main agent — loaded
/// once per session via CLAUDE.md) AND the subagent preamble in
/// `handle_subagent_pretool` (per Task/Agent call). Targets the OUTPUT
/// lever — the tokens the agent WRITES (prose and code), which output
/// compaction can't touch. Combines response concision with code
/// minimalism (reuse-before-write, YAGNI) AND safety guards (root-cause
/// fixes, no flimsier algorithm, flag deliberate shortcuts) so brevity
/// never costs quality. The reuse rung points at tokenade's own
/// `query`/`skeleton`/`impact`, which find existing code to reuse. Kept
/// tight: every byte is paid as input on every session/call.
pub const OUTPUT_BREVITY_RULES: &str =
    "Keep prose terse and code minimal — every token you write is billed as output.\n\
- **Prose:** answer directly — no preamble, recap, tool-call narration, summary, \
or emoji. Drop articles, filler (*just/really/basically/simply*) and hedging; \
fragments fine; short word over long.\n\
- **Output:** don't paste long raw output — quote the shortest decisive line. No \
decorative tables.\n\
- **Code:** write the least that works; reuse before adding (`query` / `skeleton` \
/ `impact`, stdlib, platform feature — YAGNI).\n\
- **Verbatim:** keep code, identifiers, API/CLI names and error strings exact — \
never abbreviate or paraphrase. Keep the user's language.\n\
- **Correctness first:** fix root causes not symptoms, don't downgrade the \
algorithm, don't guess APIs/flags/versions — verify.\n\
- **Full prose where terseness could mislead:** security/data-loss warnings, \
irreversible-action confirmations, multi-step sequences.";

/// The tokenade rules block that gets appended/written to each rules
/// file. Hook-first pivot: a single minimal nudge toward the tokenade
/// CLI for code exploration. The marker stays constant so we can
/// match-and-replace the stale block on upgrade.
/// The document formats tokenade can turn into text. Kept as ONE list so the
/// scaffold cannot drift from what `docs::Format` actually extracts — an agent
/// told it can read a format we do not handle will loop on an unreadable
/// binary, which is worse than not advertising it at all.
pub const DOC_EXTENSIONS: &str =
    ".pdf .docx .doc .xlsx .xls .xlsb .pptx .ppt .odt .ods .odp .odg .epub .rtf .fb2 .msg \
(and their flat-XML, macro-enabled and template variants)";

/// Images tokenade can decode. Formats the agent cannot display itself are
/// converted to PNG automatically, so this list is a capability gain, not only
/// a cost one.
pub const IMAGE_EXTENSIONS: &str =
    ".png .jpg .jpeg .gif .webp .bmp .tif .tiff .ico .tga .pnm .pbm .pgm .ppm .qoi .hdr";

/// Audio/video, which tokenade summarises (and transcribes when subtitles or a
/// local whisper are available). Separate from documents because the answer is
/// metadata + transcript, not the file's text.
pub const MEDIA_EXTENSIONS: &str =
    ".mp4 .mkv .mov .webm .avi .mp3 .wav .m4a .flac .ogg .opus (and other common containers)";

/// The one line telling an agent what tokenade adds to its file reading.
///
/// Two different truths, and stating the wrong one is harmful: where we hook
/// the Read tool the capability is INVISIBLE (the agent just Reads a .pdf and
/// gets text), so we say the tool gained the ability. Everywhere else the
/// capability exists but must be CALLED, so we give the command instead — an
/// agent told "your Read handles PDFs" on a shell-only integration would loop
/// on binary garbage.
/// The one line telling an agent how to search the web with us.
///
/// Same two-truths problem as [`read_capability_line`]. Where we intercept the
/// native search tool the capability is invisible and must NOT be advertised as
/// a command — the agent would call it redundantly. Everywhere else it is the
/// only search we offer, and staying silent means the agent burns a native
/// search (or has none at all).
pub(super) fn search_capability_line(hooks_websearch: bool) -> String {
    if hooks_websearch {
        String::new()
    } else {
        String::from(
            "## Searching the web\n\
`tokenade search \"<query>\"` — one query, fanned out across several \
independent search engines, merged, deduped and ranked by cross-engine \
agreement. Returns title/url/snippet only, so it costs a fraction of reading a \
results page. Add `--json` for machine-readable output.\n\
Follow a result with `tokenade web <url>` to read the page itself.\n\
\n",
        )
    }
}

/// Told to EVERY agent, hooked or not (D13), because batching is always cheaper:
/// for a hooked agent, three native WebFetch calls are three round-trips of
/// tool-call overhead, whereas `tokenade web <u1> <u2> <u3>` (via Bash) is one
/// call fetched concurrently; for a hookless agent it is the only web path
/// anyway. A capability nobody calls is worthless.
pub const BATCH_WEB_LINE: &str = "## Fetching or searching several things\n\
Do them in ONE call — `tokenade web <url1> <url2> …` / \
`tokenade search \"<q1>\" \"<q2>\" …` — they run concurrently, so you pay ONE \
round-trip instead of N and never re-send the context each extra turn would \
have re-sent.\n\
\n";

/// [`BATCH_WEB_LINE`] without the search half, for `TOKENADE_NO_WEBSEARCH=1`.
pub const BATCH_FETCH_LINE: &str = "## Fetching several pages\n\
Do them in ONE call — `tokenade web <url1> <url2> …` — they run concurrently, \
so you pay ONE round-trip instead of N.\n\
\n";

pub(super) fn read_capability_line(hooks_read: bool) -> String {
    if hooks_read {
        format!(
            "## Reading documents & media\n\
tokenade extends your `Read` tool: reading {DOC_EXTENSIONS} returns extracted \
text instead of failing on the binary; {MEDIA_EXTENSIONS} returns what the file \
is plus a transcript when one is available; and {IMAGE_EXTENSIONS} are decoded \
for you — any image format you cannot display yourself is converted to PNG \
automatically. Just Read the path as usual.\n\
For a big document, asking beats reading it whole — \
`tokenade read <file> --prompt \"q1, q2\"` returns only the passages that answer, \
and putting several questions in ONE comma-separated call is the CHEAPEST \
option in tokens spent: each is answered under its own heading in ONE \
round-trip, instead of re-sending the context once per question.\n\
\n"
        )
    } else {
        format!(
            "## Reading documents & media\n\
tokenade can read {DOC_EXTENSIONS} (extracted text), {MEDIA_EXTENSIONS} (what \
the file is, plus a transcript when available) and {IMAGE_EXTENSIONS} (the text \
they show, when a local tesseract is installed) — your own file reader cannot. \
Use:\n\
`tokenade read <file>` — the document as text\n\
`tokenade read <file> --prompt \"q1, q2\"` — only the passages answering your \
questions; several questions in ONE comma-separated call is the CHEAPEST option \
in tokens spent, answering each under its own heading in ONE round-trip \
instead of re-sending the context once per question.\n\
\n"
        )
    }
}

/// Pulled out of the render so the rules text has ONE definition on every
/// platform: the fingerprint gate below has to see the same bytes whether it
/// runs on Windows or not.
pub(crate) const WINDOWS_SHELL_NOTE: &str =
    " On Windows, if your commands are PowerShell or cmd (not bash), add \
`--shell powershell` or `--shell cmd` so they run under the right interpreter: \
`tokenade wrap --shell powershell '<cmd>'`.";

/// The STYLE line, when the user picked one.
///
/// The style preamble had only one outlet: a prompt hook. Agents that have
/// none — cursor, windsurf, devin, antigravity — therefore never received
/// anything, even though they all read a rules file this install already
/// writes. A rules file IS a prompt channel: it enters the context every
/// session.
///
/// It is NOT in `scaffold_block()` and that is deliberate: that block is
/// addressed by its content (the fingerprint gate compares its bytes from one
/// platform to another), and making it depend on a user setting would make two
/// machines with the same product diverge. The line is therefore added to what
/// is WRITTEN, not to what is compared, and the splice stays idempotent: it
/// compares the current rendering to the current file, so changing style
/// refreshes the block and changing nothing writes nothing.
///
/// `auto` writes NOTHING, and that is the point: `auto` means "classify every
/// prompt", which a static file cannot do. `resolve("")` returns `Off` on an
/// empty prompt, so only a PINNED style (`chat` / `coding`) reaches the file.
pub(super) fn style_line(root: &Path) -> String {
    let preamble = crate::style::load(root).resolve("").preamble();
    if preamble.is_empty() {
        return String::new();
    }
    format!("\n{preamble}\n")
}

pub fn scaffold_block(subagent_note: bool) -> String {
    scaffold_block_for(crate::detect::from_env(), subagent_note)
}

/// CLI lesson for ONE agent. `from_env()` is who *runs* tokenade (Grok
/// installing, a test, a `--version`) — not who *will read* the file.
/// Without this, `~/.claude/CLAUDE.md` received the sentence "your own file
/// reader cannot" as soon as Grok wrote the global, then "extends your Read
/// tool" at Claude's SessionStart: two contradictory versions glued together.
pub fn scaffold_block_for(agent: crate::detect::Agent, subagent_note: bool) -> String {
    render_block(BlockShape {
        hooks_read: agent.hooks_read(),
        hooks_websearch: agent.hooks_websearch(),
        subagent_note,
        with_commands: true,
    })
}

/// Lesson for an agent's GLOBAL file — only it reads it. An agent whose
/// shell hook is wired has nothing to learn from "Commands": the hook
/// compacts without it knowing, and "wrap / absolute path / stderr" cost it
/// ~150 tokens per session to describe a path it does not take.
/// Project files, shared between agents, keep the section.
pub fn global_block_for(agent: crate::detect::Agent, subagent_note: bool) -> String {
    global_block_for_readers(&[agent], subagent_note)
}

/// A global that SEVERAL agents read (`~/.claude/CLAUDE.md`: Claude, Grok in
/// compat, Kilo and OpenCode as fallback). A section only drops if EVERY
/// reader has the hook that makes it useless — rendered for Claude alone, it
/// told Grok "tokenade extends your Read tool", false for it.
pub fn global_block_for_readers(readers: &[crate::detect::Agent], subagent_note: bool) -> String {
    render_block(BlockShape {
        hooks_read: readers.iter().all(|a| a.hooks_read()),
        hooks_websearch: readers.iter().all(|a| a.hooks_websearch()),
        subagent_note,
        with_commands: !readers.iter().all(|a| a.integration().shell_hook),
    })
}

/// Which lesson a reader gets: four independent facts about who reads the
/// file, named at the call site instead of four positional booleans.
#[derive(Clone, Copy)]
pub(super) struct BlockShape {
    /// Every reader has tokenade's Read hook: the "your reader cannot" line goes.
    pub(super) hooks_read: bool,
    /// Every reader has the web-search hook.
    pub(super) hooks_websearch: bool,
    /// The reader has no per-subagent channel: the rules must say they apply
    /// to subagents.
    pub(super) subagent_note: bool,
    /// Some reader has no shell hook: the command section stays.
    pub(super) with_commands: bool,
}

impl BlockShape {
    /// All sixteen shapes, for the checks that must know every rendering.
    pub(super) fn all() -> impl Iterator<Item = BlockShape> {
        (0..16u8).map(|b| BlockShape {
            hooks_read: b & 1 != 0,
            hooks_websearch: b & 2 != 0,
            subagent_note: b & 4 != 0,
            with_commands: b & 8 != 0,
        })
    }
}

pub(super) fn render_block(shape: BlockShape) -> String {
    let BlockShape {
        hooks_read,
        hooks_websearch,
        subagent_note,
        with_commands,
    } = shape;
    // The brevity rules must reach subagents too. On agents where tokenade
    // CAN inject into a subagent's context (Claude Code: every subagent
    // inherits CLAUDE.md, and Explore/Plan get the rules in their pretool
    // preamble — see `handle_subagent_pretool`), the static note is pure
    // duplication, so we omit it. For agents where we have no per-subagent
    // injection channel (the cross-agent rule files), the note is the only
    // lever, so callers pass `true`.
    let subagent_note: &str = if subagent_note {
        "\n- Applies to the subagents you spawn."
    } else {
        ""
    };
    // The `--shell powershell|cmd` guidance only matters on Windows (where the
    // agent may emit PowerShell/cmd instead of bash). Emit it ONLY when the
    // scaffolding tokenade runs on Windows — on macOS/Linux it's dead weight,
    // and every byte is paid as input on every session.
    let windows_shell_note: &str = if cfg!(windows) {
        WINDOWS_SHELL_NOTE
    } else {
        ""
    };
    let read_capability = read_capability_line(hooks_read);
    // `TOKENADE_NO_WEBSEARCH=1` keeps the agent on its own web search (an
    // organisation that wants queries to leave only through its vendor): the
    // rules then do not send the agent to ours either.
    let web_search_off = crate::env_compat::is_truthy_one("TOKENADE_NO_WEBSEARCH");
    let search_capability = if web_search_off {
        String::new()
    } else {
        search_capability_line(hooks_websearch)
    };
    let batch_web = if web_search_off {
        BATCH_FETCH_LINE
    } else {
        BATCH_WEB_LINE
    };
    // The `exec` language list, DERIVED from `sandbox::LANGS` rather than
    // frozen in the prose. It read `sh/node/ruby/awk/jq/perl` and had lost
    // `bash`, which `exec --lang zzz` lists among its known languages — the
    // hooked-agents roster defect one size down: a roster in a sentence nobody re-checks.
    // `python` is named in the example just before, so it is excluded here.
    let exec_langs: String = crate::sandbox::LANGS
        .iter()
        .map(|l| l.name)
        .filter(|n| *n != "python")
        .collect::<Vec<_>>()
        .join("/");
    let commands: String = if with_commands {
        format!(
            "## Commands\n\
If you do not have tokenade hooks, use \
`tokenade wrap '<cmd>'` to wrap all your commands — `tokenade health` says \
whether they are INSTALLED, and names the fix when they are not, so you never \
have to guess. If there is an opportunity \
for compacting noisy output, tokenade will find it — and you will waste fewer \
tokens.{windows_shell_note}\n\
An absolute path (`/usr/bin/git`) is intercepted exactly like `git` when hooks \
are installed; where interception goes through your PATH instead, only the \
bare name is seen — so prefer the bare name if you are not sure which you \
have.\n\
`wrap` keeps the exit code exactly, and MERGES stderr into stdout — the two \
streams are compacted as one. `tokenade wrap '\''cmd'\'' 2>err.log` therefore \
writes an empty err.log; redirect from the wrapped command instead \
(`tokenade wrap '\''cmd 2>err.log'\''`).\n\
\n\
"
        )
    } else {
        String::new()
    };
    format!(
        "{SCAFFOLD_MARKER}\n\
## Explore code with the `tokenade` CLI (cheaper than reading whole \
files)\n\
Use these only when you don't yet know where code lives — if you know \
the path, open it directly:\n\
`tokenade map` (repo structure; `map <path>` for one subtree) · `skeleton <file…>` (signatures) · \
`query <symbol…>` (locate a symbol) · `impact <file…>` (dependents) · \
`semantic \"<query>\"` (search by meaning). They take MANY targets per \
call (`tokenade skeleton a.rs b.rs c.rs`) — batch in ONE turn.\n\
\n\
{read_capability}\
{search_capability}\
{batch_web}\
## Compute over data with `tokenade exec`\n\
`tokenade exec --lang python --script '<code>'` (also \
{exec_langs}) runs a capped subprocess with a scrubbed env \
— your permissions, not a jail — and returns ONLY its stdout. Data you PIPE in reaches the script's stdin (`cmd | tokenade exec …`), so a big output is filtered where it is produced instead of entering your context. Use it to COMPUTE over data — filter/aggregate a large or \
structured output, pull facts across SEVERAL files, or apply one \
mechanical edit across many files (migration, find-replace) — in ONE \
script, not one command per item. It is NOT a file reader: to read \
content, use the parallel reads above, not `exec`. Keep scripts SHORT \
(aim ≤ ~20 lines): exec is for throwaway one-shot computation, not for \
code you will edit and iterate on — every script char is billed as \
output, and a long script usually means a simpler command (or a real \
file you Write once and run) does it cheaper. Long or quote-heavy \
script? `--script-file <path>` (or `--script -` on stdin) avoids shell \
quoting entirely.\n\
\n\
{commands}## Keep output lean\n\
{OUTPUT_BREVITY_RULES}{subagent_note}\n\
<!-- /tokenade-scaffold -->\n"
    )
}

/// Every line a lesson of THIS build can contain, trimmed, markers aside: all
/// sixteen `render_block` shapes, plus the optional sections on their own
/// (`TOKENADE_NO_WEBSEARCH` swaps them at render time). What
/// `drop_echoed_lesson` checks text outside the markers against.
pub(crate) fn lesson_lines() -> std::collections::HashSet<String> {
    let mut parts: Vec<String> = BlockShape::all().map(render_block).collect();
    for on in [true, false] {
        parts.push(read_capability_line(on));
        parts.push(search_capability_line(on));
    }
    parts.push(BATCH_WEB_LINE.to_string());
    parts.push(BATCH_FETCH_LINE.to_string());
    parts
        .iter()
        .flat_map(|p| p.lines())
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != SCAFFOLD_MARKER && *l != SCAFFOLD_END_MARKER)
        .map(String::from)
        .collect()
}

/// The scaffold rules as plain text WITHOUT the HTML sentinel lines —
/// for injecting via a SessionStart hook's `additionalContext`.
///
/// Why this exists: Claude Code loads `CLAUDE.md` into the context
/// window at session boot, BEFORE SessionStart hooks run. So a
/// `CLAUDE.md` that `ensure()` *just* wrote (first session in a
/// project, or a `SCAFFOLD_VERSION` bump) is only visible to the NEXT
/// session. To make the rules land in the CURRENT session we re-emit
/// them as `additionalContext` — the same content as
/// [`scaffold_block`], minus the `<!-- tokenade-scaffold -->` /
/// `<!-- /tokenade-scaffold -->` markers (those only matter for the
/// on-disk in-place upgrade path, not for context injection).
pub fn scaffold_block_plain() -> String {
    // Injected as a Claude SessionStart additionalContext; Claude subagents
    // get the brevity rules via CLAUDE.md inheritance / the pretool preamble,
    // so no static subagent note is needed here.
    scaffold_block(false)
        .lines()
        .filter(|l| {
            let t = l.trim();
            t != SCAFFOLD_MARKER && t != SCAFFOLD_END_MARKER
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}
