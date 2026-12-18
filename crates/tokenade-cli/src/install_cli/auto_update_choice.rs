//! The automatic-update question of `tokenade install` (decision of 17/12,
//! delivery-os item 405, #17). The rules live in `tokenade_core::updater`
//! (`updater/CDC.md`); this module only reads the flags, asks, and says it.

use std::io::{BufRead, IsTerminal, Write};
use tokenade_core::updater::{self, Consent, InstallFlag};

pub(super) fn install_flag(rest: &[String]) -> InstallFlag {
    let on = rest.iter().any(|a| a == "--auto-update");
    let off = rest.iter().any(|a| a == "--no-auto-update");
    match (on, off) {
        (true, true) => InstallFlag::Both,
        (true, false) => InstallFlag::On,
        (false, true) => InstallFlag::Off,
        (false, false) => InstallFlag::None,
    }
}

/// The contradiction is refused before anything is written (CDC rule 3).
pub(super) fn refuse_conflict(flag: InstallFlag) -> Option<i32> {
    (flag == InstallFlag::Both).then(|| {
        eprintln!("✗ --auto-update and --no-auto-update contradict each other: keep one.");
        2
    })
}

/// Ask when the rules say so, record the answer, and tell the user where they
/// stand. `--yes` and `--dry-run` never wait on a question.
pub(super) fn settle(flag: InstallFlag, assume_yes: bool, dry_run: bool) {
    let current = updater::consent();
    let interactive = !assume_yes
        && !dry_run
        && std::io::stdin().is_terminal()
        && std::io::stdout().is_terminal();
    let answer = updater::install_asks(current, flag, interactive).then(ask);
    let planned =
        || updater::consent_after_install(current, flag, interactive, answer.as_deref()).ok();
    let choice = if dry_run {
        planned()
    } else {
        match updater::consent_install(flag, interactive, answer.as_deref()) {
            Ok(c) => Some(c),
            Err(e) => {
                eprintln!("⚠ could not record the automatic-update choice: {e}");
                planned()
            }
        }
    };
    let Some(choice) = choice else {
        return;
    };
    let decided_now = answer.is_some() || flag != InstallFlag::None;
    match choice {
        Consent::Unset if !updater::is_opted_out() => println!(
            "ℹ Tokenade updates itself daily (signed releases only). Turn it off with: tokenade upgrade --off"
        ),
        Consent::On if decided_now => {
            println!("✓ Automatic updates on. Turn them off with: tokenade upgrade --off")
        }
        Consent::Off if decided_now => println!(
            "✓ Automatic updates off. Update by hand with `tokenade upgrade`; back on with: tokenade upgrade --on"
        ),
        _ => {}
    }
}

fn ask() -> String {
    print!("Keep Tokenade up to date automatically? [Y/n] ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    line
}
