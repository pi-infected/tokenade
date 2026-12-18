//! Flags of `tokenade read`, peeled off before the path.

use super::*;

/// What the flags asked for, and the arguments left once they are removed.
pub(super) struct ReadArgs {
    pub(super) prompt: Option<String>,
    pub(super) cmd_hint: Option<String>,
    pub(super) frames: Option<usize>,
    pub(super) line_range: Option<(usize, usize)>,
    pub(super) rest: Vec<String>,
}

/// `Err` carries the exit code: every refusal here is a usage error.
pub(super) fn parse_read_args(rest: &[String]) -> Result<ReadArgs, i32> {
    // A question is the difference between retrieval and truncation. `web`
    // already accepts one (WebFetch always carried the agent's `prompt`); the
    // catch-all entry point could only ever say "all of it, folded". Same flag,
    // same engine, same budget — RAG needs a query, and this is where the agent
    // can give one.
    let mut prompt: Option<String> = None;
    let mut cmd_hint: Option<String> = None;
    let mut frames: Option<usize> = None;
    let mut line_range: Option<(usize, usize)> = None;
    let mut rest_owned: Vec<String> = Vec::with_capacity(rest.len());
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--prompt" | "--question" | "-q" => match it.next() {
                Some(v) => prompt = Some(v.clone()),
                None => {
                    eprintln!("tokenade read: --prompt requires a value");
                    return Err(2);
                }
            },
            // `--frames [N]` — video only, opt-in (frames are the expensive
            // way to read a video). Bare `--frames` uses the default cap.
            // The command that PRODUCED this text, when the caller knows it.
            // Content sniffing alone cannot pick a per-command compactor:
            // measured 2026-08-07, `git log --oneline` and `git status` piped
            // through `tokenade read -` came back at 100 % of their size while
            // the same output through `tokenade wrap` folded to 5 % and 79 %.
            // The plugin bridges (opencode/hermes/cline/kilo/pi/openclaw) all
            // call `read -`, so every plugin agent was getting NO compaction on
            // exactly the output the command compactors exist for.
            "--cmd" | "--command" => match it.next() {
                Some(v) => cmd_hint = Some(v.clone()),
                None => {
                    eprintln!("tokenade read: --cmd requires a value");
                    return Err(2);
                }
            },
            // A RANGE, not a truncation: the caller names the region and gets
            // exactly it, with a line count it can page through.
            "--lines" | "--line" | "-L" => match it.next() {
                Some(v) => match parse_line_spec(v) {
                    Ok(r) => line_range = Some(r),
                    Err(why) => {
                        eprintln!("tokenade read: --lines {why}");
                        return Err(2);
                    }
                },
                None => {
                    eprintln!("tokenade read: --lines requires a value (e.g. `--lines 120-260`)");
                    return Err(2);
                }
            },
            "--frames" => {
                let n = it.clone().next().and_then(|v| v.parse::<usize>().ok());
                if n.is_some() {
                    it.next();
                }
                frames = Some(n.unwrap_or(tokenade_core::media::DEFAULT_MAX_FRAMES));
            }
            _ => rest_owned.push(a.clone()),
        }
    }
    Ok(ReadArgs {
        prompt,
        cmd_hint,
        frames,
        line_range,
        rest: rest_owned,
    })
}
