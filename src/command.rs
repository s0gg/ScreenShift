//! Operations the user can request.

use crate::model::MonitorNumber;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Move every window on `from` to `to`.
    Move {
        from: MonitorNumber,
        to: MonitorNumber,
    },
    /// Exchange all windows between two monitors.
    Swap { a: MonitorNumber, b: MonitorNumber },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    UnknownVerb(String),
    WrongArgumentCount { verb: String },
    InvalidMonitor(String),
    SameMonitor(MonitorNumber),
    NoSuchMonitor(MonitorNumber),
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownVerb(v) => write!(f, "unknown command: {v}"),
            Self::WrongArgumentCount { verb } => {
                write!(f, "{verb} takes two monitor numbers (e.g. {verb} 1 2)")
            }
            Self::InvalidMonitor(s) => write!(f, "not a monitor number: {s}"),
            Self::SameMonitor(n) => write!(f, "monitor {n} was given twice"),
            Self::NoSuchMonitor(n) => write!(f, "there is no monitor {n}"),
        }
    }
}

impl std::error::Error for CommandError {}

impl Command {
    /// Parses arguments such as `["move", "1", "2"]`.
    pub fn parse<S: AsRef<str>>(args: &[S]) -> Result<Self, CommandError> {
        let args: Vec<&str> = args.iter().map(AsRef::as_ref).collect();
        let (verb, monitors) = match args.as_slice() {
            [verb @ ("move" | "swap"), rest @ ..] => (*verb, rest),
            other => {
                let verb = other.first().copied().unwrap_or_default();
                return Err(CommandError::UnknownVerb(verb.to_owned()));
            }
        };
        let [first, second] = monitors else {
            return Err(CommandError::WrongArgumentCount {
                verb: verb.to_owned(),
            });
        };
        let (first, second) = (parse_monitor(first)?, parse_monitor(second)?);
        let command = match verb {
            "move" => Command::Move {
                from: first,
                to: second,
            },
            _ => Command::Swap {
                a: first,
                b: second,
            },
        };
        command.ensure_distinct()?;
        Ok(command)
    }

    /// The two monitors involved.
    pub fn monitors(&self) -> (MonitorNumber, MonitorNumber) {
        match *self {
            Command::Move { from, to } => (from, to),
            Command::Swap { a, b } => (a, b),
        }
    }

    pub fn ensure_distinct(&self) -> Result<(), CommandError> {
        match self.monitors() {
            (a, b) if a == b => Err(CommandError::SameMonitor(a)),
            _ => Ok(()),
        }
    }
}

fn parse_monitor(s: &str) -> Result<MonitorNumber, CommandError> {
    match s.parse() {
        Ok(n) if n > 0 => Ok(n),
        _ => Err(CommandError::InvalidMonitor(s.to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_move_and_swap() {
        assert_eq!(
            Command::parse(&["move", "1", "2"]),
            Ok(Command::Move { from: 1, to: 2 })
        );
        assert_eq!(
            Command::parse(&["swap", "3", "1"]),
            Ok(Command::Swap { a: 3, b: 1 })
        );
    }

    #[test]
    fn rejects_bad_input() {
        let count = |verb: &str| Err(CommandError::WrongArgumentCount { verb: verb.into() });
        assert_eq!(Command::parse(&["move", "1"]), count("move"));
        assert_eq!(Command::parse(&["swap", "1", "2", "3"]), count("swap"));
        assert_eq!(
            Command::parse(&["shuffle", "1", "2"]),
            Err(CommandError::UnknownVerb("shuffle".into()))
        );
        assert_eq!(
            Command::parse(&["move", "one", "2"]),
            Err(CommandError::InvalidMonitor("one".into()))
        );
        assert_eq!(
            Command::parse(&["move", "0", "2"]),
            Err(CommandError::InvalidMonitor("0".into()))
        );
        assert_eq!(
            Command::parse(&["swap", "2", "2"]),
            Err(CommandError::SameMonitor(2))
        );
    }
}
