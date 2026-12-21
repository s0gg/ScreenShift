//! Command line argument parsing.

use crate::command::{Command, CommandError};

pub const USAGE: &str = "\
Move or swap all windows between monitors.

Usage:
  screenshift list              List monitors and the windows on them
  screenshift move <FROM> <TO>  Move every window on FROM to TO
  screenshift swap <A> <B>      Swap the windows of monitors A and B

Options:
  --dry-run    Show what move or swap would do without moving anything

For the tray app, run screenshift-tray.exe.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invocation {
    Help,
    List,
    Run { command: Command, dry_run: bool },
}

pub fn parse<S: AsRef<str>>(args: &[S]) -> Result<Invocation, CommandError> {
    let mut args: Vec<&str> = args.iter().map(AsRef::as_ref).collect();
    if args.is_empty() || args.iter().any(|a| matches!(*a, "help" | "--help" | "-h")) {
        return Ok(Invocation::Help);
    }
    if args == ["list"] {
        return Ok(Invocation::List);
    }
    let count = args.len();
    args.retain(|a| *a != "--dry-run");
    let dry_run = args.len() != count;
    if let Some(option) = args.iter().find(|a| a.starts_with('-')) {
        return Err(CommandError::UnknownOption(option.to_string()));
    }
    Ok(Invocation::Run { command: Command::parse(&args)?, dry_run })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_is_shown_on_request_or_without_arguments() {
        assert_eq!(parse::<&str>(&[]), Ok(Invocation::Help));
        for arg in ["help", "--help", "-h"] {
            assert_eq!(parse(&[arg]), Ok(Invocation::Help));
        }
        assert_eq!(parse(&["move", "--help"]), Ok(Invocation::Help));
    }

    #[test]
    fn list() {
        assert_eq!(parse(&["list"]), Ok(Invocation::List));
    }

    #[test]
    fn dry_run_may_appear_anywhere() {
        let command = Command::Move { from: 1, to: 2 };
        assert_eq!(parse(&["move", "1", "2"]), Ok(Invocation::Run { command, dry_run: false }));
        for args in [["move", "1", "2", "--dry-run"], ["--dry-run", "move", "1", "2"]] {
            assert_eq!(parse(&args), Ok(Invocation::Run { command, dry_run: true }));
        }
    }

    #[test]
    fn unknown_options_never_run_the_command() {
        // A typo such as `--dryrun` must not end up moving windows for real.
        assert_eq!(
            parse(&["move", "1", "2", "--dryrun"]),
            Err(CommandError::UnknownOption("--dryrun".into()))
        );
        assert!(parse(&["launch"]).is_err());
    }
}
