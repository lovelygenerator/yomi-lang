//! Contracts for Yomi scripts.
//!
//! A contract (`名前.contract.yomi`) names a module of the scripts and states rules on it, without changing the scripts:
//!
//! - `uses`: the host commands the module (or one label) may call.
//! - `modifies`: the module variables (`save var` and `persistent var`) the module's labels (or one label) may write.
//! - `invariant`: an expression that must be true at every stop point, every idle state and the end.
//! - `ensures`: an expression that must be true at the end.
//! - `requires` (in a `label` block): an expression that must be true each time the label is entered.
//! - `reach`: a label or a stop point that some path must get to (with `where`, where an expression is true).
//! - `terminates within`: every path must end within a number of answers.
//! - `can always end`: from every state reached, some way must lead to the end.
//! - `protocol`: the order and the number of the stops at stop commands on one path (`before`, `at most`, `never after`),
//!   and what must happen before a path ends (`eventually`, `leads to`). A command can be counted only when it was answered
//!   with a value (`returns`).
//! - `input` and `event`: the answers to try at stop commands while exploring.
//!
//! [`check_static`] checks `uses` and `modifies` against a compiled program, without running it. [`ContractHost`] checks
//! the other rules while [`yomi_core::tools::explore::explore_with`] explores the branches, so that a broken invariant comes
//! back with a shortest path to it (the seed and the answers). [`ContractHost::reach_outcomes`] then tells which `reach`
//! lines were met (with a shortest path as the evidence).
//!
//! [`auto_answers`] makes answers for a stop command that has no other answers, from its return type and the literals of
//! the program.
//!
//! A contract can also be built in code ([`Contract::new`] and the `with_*` methods) and written in the form of a
//! contract file ([`Contract::to_source`]).
//!
//! [`format()`] puts a contract file in its standard form, keeping the order of its lines and its comments. [`editor`] has
//! what editors need from a contract file alone (its names, what can be completed at a position, its outline); `yomi lsp`
//! resolves the names against the compiled scripts.
//!
//! ```
//! use yomi_contract::{check_static, parse, validate};
//! use yomi_core::{CompileOptions, Registry, Source, compile};
//!
//! let contracts = parse("contract shop for shop {\n    modifies gold\n}\n").unwrap();
//! let src = "save var gold: int = 0\nsave var debt: int = 0\n\nlabel start {\n    debt += 1\n}\n";
//! let registry = Registry::new();
//! let (program, _) = compile(&[Source::core("shop", src)], &registry, &CompileOptions::default()).unwrap();
//! assert!(validate(&program, &registry, &contracts[0]).is_empty());
//! let breaches = check_static(&program, &contracts[0]);
//! assert_eq!(breaches.len(), 1);
//! ```
//!
//! The specification is `spec/dsl/contract/` (the contract files) and `spec/host/22-contract.md` (the API) in the
//! repository. The API is unstable while the version is 0.x.

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]

mod auto;
mod check;
pub mod editor;
mod format;
mod host;
mod syntax;

pub use auto::{auto_answers, command_auto_answers};
pub use check::{Breach, BreachKind, check_static, validate};
pub use format::format;
pub use host::{ContractHost, ReachOutcome, Rule, RuleKind, input_values};
pub use syntax::parse;

/// One contract: the rules on one module.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Contract {
    /// The name of the contract.
    pub name: String,
    /// The module the rules are on.
    pub module: String,
    /// The line of `contract` (from 1).
    pub line: u32,
    /// The invariants, in the order written.
    pub invariants: Vec<Invariant>,
    /// The `protocol` lines, in the order written.
    pub protocols: Vec<Protocol>,
    /// The `ensures` lines, in the order written.
    pub ensures: Vec<Condition>,
    /// The `reach` lines, in the order written.
    pub reaches: Vec<Reach>,
    /// The `terminates within` line.
    pub terminates: Option<Terminates>,
    /// The line of `can always end` (from 1; 0 if built in code). `None` without the line.
    pub can_always_end: Option<u32>,
    /// The commands every label and `fn` of the module may call. `None` without a `uses` line.
    pub uses: Option<Vec<Name>>,
    /// The module variables every label of the module may write. `None` without a `modifies` line.
    pub modifies: Option<Vec<Name>>,
    /// The rules on single labels.
    pub labels: Vec<LabelRules>,
    /// The answers to try at stop commands.
    pub inputs: Vec<Input>,
    /// The events to try at `event::wait` (name and data).
    pub events: Vec<(String, String)>,
}

impl Contract {
    /// An empty contract on `module`, to be built in code. Its lines (and those of the rules added) are 0.
    pub fn new(name: impl Into<String>, module: impl Into<String>) -> Self {
        Contract {
            name: name.into(),
            module: module.into(),
            line: 0,
            invariants: Vec::new(),
            protocols: Vec::new(),
            ensures: Vec::new(),
            reaches: Vec::new(),
            terminates: None,
            can_always_end: None,
            uses: None,
            modifies: None,
            labels: Vec::new(),
            inputs: Vec::new(),
            events: Vec::new(),
        }
    }

    /// Adds an invariant (a Yomi expression).
    pub fn with_invariant(mut self, expr: impl Into<String>) -> Self {
        self.invariants.push(Invariant {
            expr: expr.into(),
            line: 0,
        });
        self
    }

    /// Adds a `protocol` line.
    pub fn with_protocol(mut self, kind: ProtocolKind) -> Self {
        self.protocols.push(Protocol { kind, line: 0 });
        self
    }

    /// Adds an `ensures` line (a Yomi expression).
    pub fn with_ensures(mut self, expr: impl Into<String>) -> Self {
        self.ensures.push(Condition {
            expr: expr.into(),
            line: 0,
        });
        self
    }

    /// Adds a `reach` line: a label (`label`, `module::label`) or a stop point with a stable ID (`label#id`), and the
    /// expression of `where`.
    pub fn with_reach(mut self, target: impl Into<String>, condition: Option<String>) -> Self {
        self.reaches.push(Reach {
            target: target.into(),
            condition,
            line: 0,
        });
        self
    }

    /// Sets `terminates within <answers>`.
    pub fn with_terminates_within(mut self, answers: u32) -> Self {
        self.terminates = Some(Terminates { answers, line: 0 });
        self
    }

    /// Sets `can always end`.
    pub fn with_can_always_end(mut self) -> Self {
        self.can_always_end = Some(0);
        self
    }

    /// Adds commands to `uses` (makes the list, empty if `commands` is empty).
    pub fn with_uses<S: Into<String>>(mut self, commands: impl IntoIterator<Item = S>) -> Self {
        extend_names(&mut self.uses, commands);
        self
    }

    /// Adds module variables to `modifies` (makes the list, empty if `variables` is empty).
    pub fn with_modifies<S: Into<String>>(
        mut self,
        variables: impl IntoIterator<Item = S>,
    ) -> Self {
        extend_names(&mut self.modifies, variables);
        self
    }

    /// Adds the rules on one label.
    pub fn with_label(mut self, rules: LabelRules) -> Self {
        self.labels.push(rules);
        self
    }

    /// Adds answers to try at a stop command.
    pub fn with_input(mut self, command: impl Into<String>, values: InputValues) -> Self {
        self.inputs.push(Input {
            command: command.into(),
            values,
            line: 0,
        });
        self
    }

    /// Adds an event to try at `event::wait` (`data` may be empty).
    pub fn with_event(mut self, name: impl Into<String>, data: impl Into<String>) -> Self {
        self.events.push((name.into(), data.into()));
        self
    }

    /// The contract with every line set to 0, to compare a contract read from a file with one built in code.
    pub fn without_lines(mut self) -> Self {
        fn names(list: &mut Option<Vec<Name>>) {
            list.iter_mut().flatten().for_each(|n| n.line = 0);
        }
        self.line = 0;
        self.invariants.iter_mut().for_each(|i| i.line = 0);
        self.protocols.iter_mut().for_each(|p| p.line = 0);
        self.ensures.iter_mut().for_each(|e| e.line = 0);
        self.reaches.iter_mut().for_each(|r| r.line = 0);
        if let Some(t) = &mut self.terminates {
            t.line = 0;
        }
        if let Some(l) = &mut self.can_always_end {
            *l = 0;
        }
        names(&mut self.uses);
        names(&mut self.modifies);
        for l in &mut self.labels {
            l.line = 0;
            names(&mut l.uses);
            names(&mut l.modifies);
            l.requires.iter_mut().for_each(|r| r.line = 0);
        }
        self.inputs.iter_mut().for_each(|i| i.line = 0);
        self
    }

    /// The contract written in the form of a contract file, one declaration a line. [`parse`] reads it back as the same
    /// contract except for the lines, unless a name or an expression cannot be written in that form (such as one with a
    /// line break, `,` or `//`).
    pub fn to_source(&self) -> String {
        syntax::write(self)
    }
}

impl LabelRules {
    /// Empty rules on `label`, to be built in code.
    pub fn new(label: impl Into<String>) -> Self {
        LabelRules {
            label: label.into(),
            line: 0,
            uses: None,
            modifies: None,
            requires: Vec::new(),
        }
    }

    /// Adds a `requires` line (a Yomi expression, evaluated each time the label is entered).
    pub fn with_requires(mut self, expr: impl Into<String>) -> Self {
        self.requires.push(Condition {
            expr: expr.into(),
            line: 0,
        });
        self
    }

    /// Adds commands to `uses` (makes the list, empty if `commands` is empty).
    pub fn with_uses<S: Into<String>>(mut self, commands: impl IntoIterator<Item = S>) -> Self {
        extend_names(&mut self.uses, commands);
        self
    }

    /// Adds module variables to `modifies` (makes the list, empty if `variables` is empty).
    pub fn with_modifies<S: Into<String>>(
        mut self,
        variables: impl IntoIterator<Item = S>,
    ) -> Self {
        extend_names(&mut self.modifies, variables);
        self
    }
}

fn extend_names<S: Into<String>>(list: &mut Option<Vec<Name>>, names: impl IntoIterator<Item = S>) {
    list.get_or_insert_with(Vec::new)
        .extend(names.into_iter().map(|n| Name {
            text: n.into(),
            line: 0,
        }));
}

/// An `invariant` line.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Invariant {
    /// The expression (Yomi), evaluated in the module of the contract.
    pub expr: String,
    /// The line (from 1).
    pub line: u32,
}

/// An `ensures` or `requires` line.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Condition {
    /// The expression (Yomi).
    pub expr: String,
    /// The line (from 1).
    pub line: u32,
}

/// A `reach` line.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Reach {
    /// The label (`label`, `module::label`) or the stop point (`label#id`, `module::label#id`), as written.
    pub target: String,
    /// The expression after `where`.
    pub condition: Option<String>,
    /// The line (from 1).
    pub line: u32,
}

impl Reach {
    /// The line as written in a contract file, after `reach`.
    pub fn text(&self) -> String {
        match &self.condition {
            Some(c) => format!("{} where {c}", self.target),
            None => self.target.clone(),
        }
    }
}

/// A `terminates within` line.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Terminates {
    /// The largest number of answers on a path.
    pub answers: u32,
    /// The line (from 1).
    pub line: u32,
}

/// A `protocol` line.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Protocol {
    /// What the line asks.
    pub kind: ProtocolKind,
    /// The line (from 1).
    pub line: u32,
}

/// What a `protocol` line asks of the stops at stop commands on one path. Commands are full names without `@`. `returns`
/// (a JSON value read with the command's return type) makes a stop count only when it was answered with that value.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolKind {
    /// `protocol <first> [returns <v>] before <then>`: a stop at `then` needs an earlier stop at `first`.
    Before {
        /// The command that must come first.
        first: String,
        /// The answer `first` must have been given.
        returns: Option<String>,
        /// The command that needs it.
        then: String,
    },
    /// `protocol <command> [returns <v>] at most <times>`: at most `times` stops at `command` (answered with `returns`).
    AtMost {
        /// The command.
        command: String,
        /// The answer counted.
        returns: Option<String>,
        /// The largest number of stops.
        times: u32,
    },
    /// `protocol <command> never after <after> [returns <v>]`: no stop at `command` after a stop at `after`.
    NeverAfter {
        /// The command that must not come.
        command: String,
        /// The command after which it must not come.
        after: String,
        /// The answer `after` must have been given.
        returns: Option<String>,
    },
    /// `protocol <command> [returns <v>] eventually`: a path that ends has stopped at `command`.
    Eventually {
        /// The command.
        command: String,
        /// The answer it must have been given.
        returns: Option<String>,
    },
    /// `protocol <trigger> leads to <command> [returns <v>]`: on a path that ends, each stop at `trigger` is followed by a
    /// stop at `command`.
    LeadsTo {
        /// The command that asks for the other.
        trigger: String,
        /// The command that must follow.
        command: String,
        /// The answer it must be given.
        returns: Option<String>,
    },
}

impl ProtocolKind {
    /// The code of a broken rule of this kind (`before`, `at_most`, `never_after`, `eventually`, `leads_to`), the
    /// [`yomi_core::tools::explore::Violation::message`].
    pub fn code(&self) -> &'static str {
        match self {
            Self::Before { .. } => "before",
            Self::AtMost { .. } => "at_most",
            Self::NeverAfter { .. } => "never_after",
            Self::Eventually { .. } => "eventually",
            Self::LeadsTo { .. } => "leads_to",
        }
    }

    /// The commands the line names.
    pub fn commands(&self) -> Vec<&str> {
        match self {
            Self::Before { first, then, .. } => vec![first, then],
            Self::AtMost { command, .. } | Self::Eventually { command, .. } => vec![command],
            Self::NeverAfter { command, after, .. } => vec![command, after],
            Self::LeadsTo {
                trigger, command, ..
            } => vec![trigger, command],
        }
    }

    /// The command that `returns` is on and the value, if the line has one.
    pub fn returns(&self) -> Option<(&str, &str)> {
        let (command, value) = match self {
            Self::Before { first, returns, .. } => (first, returns),
            Self::AtMost {
                command, returns, ..
            }
            | Self::Eventually { command, returns }
            | Self::LeadsTo {
                command, returns, ..
            } => (command, returns),
            Self::NeverAfter { after, returns, .. } => (after, returns),
        };
        value.as_deref().map(|v| (command.as_str(), v))
    }

    /// The line as written in a contract file, after `protocol`.
    pub fn text(&self) -> String {
        let ret = |r: &Option<String>| match r {
            Some(v) => format!(" returns {v}"),
            None => String::new(),
        };
        match self {
            Self::Before {
                first,
                returns,
                then,
            } => format!("@{first}{} before @{then}", ret(returns)),
            Self::AtMost {
                command,
                returns,
                times,
            } => format!("@{command}{} at most {times}", ret(returns)),
            Self::NeverAfter {
                command,
                after,
                returns,
            } => format!("@{command} never after @{after}{}", ret(returns)),
            Self::Eventually { command, returns } => {
                format!("@{command}{} eventually", ret(returns))
            }
            Self::LeadsTo {
                trigger,
                command,
                returns,
            } => format!("@{trigger} leads to @{command}{}", ret(returns)),
        }
    }
}

/// A command or variable name in a `uses` or `modifies` line.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    /// The name as written, without `@`. A command may end with `::*` (every command of a package); a variable without a
    /// module is one of the module of the contract.
    pub text: String,
    /// The line (from 1).
    pub line: u32,
}

/// A `label` block.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct LabelRules {
    /// The name of the label (in the module of the contract).
    pub label: String,
    /// The line of `label` (from 1).
    pub line: u32,
    /// The commands the label (and the `fn`s it calls) may call.
    pub uses: Option<Vec<Name>>,
    /// The module variables the label may write.
    pub modifies: Option<Vec<Name>>,
    /// The conditions checked each time the label is entered, in the order written.
    pub requires: Vec<Condition>,
}

/// An `input` line.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    /// The stop command.
    pub command: String,
    /// The answers.
    pub values: InputValues,
    /// The line (from 1).
    pub line: u32,
}

/// The answers of an `input` line.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum InputValues {
    /// One value in JSON (`input cmd = 42`).
    Json(String),
    /// The edges of a range of `int` (`input cmd in -100..=100`).
    IntRange(i64, i64),
}

/// An error in a contract file.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct ContractError {
    /// The line (from 1).
    pub line: u32,
    /// The column (from 1).
    pub col: u32,
    /// What is wrong.
    pub kind: ErrorKind,
}

/// What is wrong in a contract file.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum ErrorKind {
    /// The line is not what can be written there (the text is what was expected).
    Expected(&'static str),
    /// A `{` has no `}`.
    Unclosed,
    /// The program has no such module.
    UnknownModule(String),
    /// The module has no such label.
    UnknownLabel(String),
    /// No such module variable (written as `module::name`).
    UnknownVariable(String),
    /// The registry has no such command (or no command of such a package).
    UnknownCommand(String),
    /// `input` or `protocol` is given for a command that is not a stop command.
    NotStopCommand(String),
    /// The value of an `input` line is not a value of the command's return type.
    BadValue {
        /// The command.
        command: String,
        /// The error of reading the JSON.
        error: yomi_core::DeclError,
    },
    /// `input … in a..=b` for a command whose return type is not `int`.
    NotIntCommand(String),
    /// `input … in a..=b` goes out of the range of the command's return value ([`yomi_core::Registry::returns_range`]).
    InputOutOfRange {
        /// The command.
        command: String,
        /// The range of the return value (written as `0..=100`).
        range: String,
    },
    /// An expression (`invariant`, `ensures`, `requires`, `where`) does not compile (the diagnostics are those of the core).
    InvalidExpression(Vec<yomi_core::Diagnostic>),
    /// An expression is not a `bool` (the type it is).
    NotBool(String),
    /// The target of a `reach` line is not a label, or not a stop point with that stable ID.
    UnknownTarget(String),
    /// `terminates within` or `can always end` is written twice in one contract.
    Duplicate(&'static str),
}

impl ErrorKind {
    /// The code of the error (`contract_*`).
    pub fn code(&self) -> &'static str {
        match self {
            Self::Expected(_) => "contract_syntax",
            Self::Unclosed => "contract_unclosed",
            Self::UnknownModule(_) => "contract_unknown_module",
            Self::UnknownLabel(_) => "contract_unknown_label",
            Self::UnknownVariable(_) => "contract_unknown_variable",
            Self::UnknownCommand(_) => "contract_unknown_command",
            Self::NotStopCommand(_) => "contract_not_stop_command",
            Self::BadValue { .. } => "contract_bad_value",
            Self::NotIntCommand(_) => "contract_not_int_command",
            Self::InputOutOfRange { .. } => "contract_input_out_of_range",
            Self::InvalidExpression(_) => "contract_invalid_expression",
            Self::NotBool(_) => "contract_not_bool",
            Self::UnknownTarget(_) => "contract_unknown_target",
            Self::Duplicate(_) => "contract_duplicate",
        }
    }
}

impl core::fmt::Display for ContractError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} at {}:{}", self.kind.code(), self.line, self.col)
    }
}

impl core::error::Error for ContractError {}
