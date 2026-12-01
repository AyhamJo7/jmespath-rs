//! The part of Python 3.12's `argparse` the package's command-line tools use: options with or
//! without a value (`-f x`, `--filename=x`, `-fx`, unique `--file` prefixes), `store_true`
//! flags, `nargs='+'`, positionals, `--`, and argparse's error and help output. Each tool gives
//! its usage and help text as argparse prints them.

use jmespath_rs::port::api::{Value, py_repr};

fn str_repr(text: &str) -> String {
    py_repr(&Value::Str(text.to_string()))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// `-h/--help`: print the help and exit 0.
    Help,
    /// `store_true`.
    Flag,
    /// One value.
    Value,
    /// `nargs='+'`: one value or more.
    Values,
}

pub struct Opt {
    /// The option strings, as argparse names the action in errors (`-f/--filename`).
    pub strings: &'static [&'static str],
    pub dest: &'static str,
    pub action: Action,
}

pub struct Spec {
    pub prog: &'static str,
    /// argparse's usage text, without the `usage: ` prefix.
    pub usage: String,
    /// The whole `--help` output.
    pub help: String,
    pub options: Vec<Opt>,
    /// Positional destinations, each taking one value, in order.
    pub positionals: Vec<&'static str>,
    /// A `type=` conversion: called with an option's destination and each value as it is
    /// consumed, it gives argparse's error message for a value it rejects.
    pub check: Option<fn(&str, &str) -> Option<String>>,
}

#[derive(Default, Debug)]
pub struct Matches {
    pub values: Vec<(&'static str, Vec<String>)>,
    pub flags: Vec<&'static str>,
}

impl Matches {
    pub fn value(&self, dest: &str) -> Option<&str> {
        self.values
            .iter()
            .rev()
            .find(|(d, _)| *d == dest)
            .and_then(|(_, v)| v.first().map(String::as_str))
    }

    pub fn values(&self, dest: &str) -> Option<&[String]> {
        self.values
            .iter()
            .rev()
            .find(|(d, _)| *d == dest)
            .map(|(_, v)| v.as_slice())
    }

    pub fn flag(&self, dest: &str) -> bool {
        self.flags.contains(&dest)
    }
}

/// What parsing did: the arguments, or what to print and the exit code.
pub enum Outcome {
    Parsed(Matches),
    Exit {
        stdout: String,
        stderr: String,
        code: i32,
    },
}

fn is_negative_number(arg: &str) -> bool {
    let Some(rest) = arg.strip_prefix('-') else {
        return false;
    };
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    digits(rest)
        || rest
            .split_once('.')
            .is_some_and(|(a, b)| a.chars().all(|c| c.is_ascii_digit()) && digits(b))
}

/// What an argument is: a positional, an option (with a value attached to it), an unknown
/// option, or an argparse error.
enum Kind<'a> {
    Positional,
    Option(&'a Opt, Option<String>),
    Unknown,
    Error(String),
}

impl Spec {
    fn error(&self, message: &str) -> Outcome {
        Outcome::Exit {
            stdout: String::new(),
            stderr: format!("usage: {}\n{}: error: {message}\n", self.usage, self.prog),
            code: 2,
        }
    }

    fn find(&self, string: &str) -> Option<&Opt> {
        self.options.iter().find(|o| o.strings.contains(&string))
    }

    fn classify<'a>(&'a self, arg: &str) -> Kind<'a> {
        if !arg.starts_with('-') || arg == "-" {
            return Kind::Positional;
        }
        if let Some(opt) = self.find(arg) {
            return Kind::Option(opt, None);
        }
        if let Some((name, value)) = arg.split_once('=')
            && let Some(opt) = self.find(name)
        {
            return Kind::Option(opt, Some(value.to_string()));
        }
        let mut matches: Vec<(&Opt, &str, Option<String>)> = Vec::new();
        if arg.starts_with("--") {
            let (prefix, value) = match arg.split_once('=') {
                Some((p, v)) => (p, Some(v.to_string())),
                None => (arg, None),
            };
            for opt in &self.options {
                for s in opt.strings.iter().filter(|s| s.starts_with("--")) {
                    if s.starts_with(prefix) {
                        matches.push((opt, s, value.clone()));
                    }
                }
            }
        } else {
            let short: String = arg.chars().take(2).collect();
            let rest: String = arg.chars().skip(2).collect();
            for opt in &self.options {
                for s in opt.strings {
                    if *s == short {
                        matches.push((opt, s, Some(rest.clone())));
                    } else if s.starts_with(arg) {
                        matches.push((opt, s, None));
                    }
                }
            }
        }
        match matches.len() {
            0 => {}
            1 => {
                let (opt, _, value) = matches
                    .pop()
                    .map_or((None, "", None), |(o, s, v)| (Some(o), s, v));
                if let Some(opt) = opt {
                    return Kind::Option(opt, value);
                }
            }
            _ => {
                let names: Vec<&str> = matches.iter().map(|m| m.1).collect();
                let prefix = arg.split_once('=').map_or(arg, |(p, _)| p);
                return Kind::Error(format!(
                    "ambiguous option: {prefix} could match {}",
                    names.join(", ")
                ));
            }
        }
        if is_negative_number(arg) || arg.contains(' ') {
            return Kind::Positional;
        }
        Kind::Unknown
    }

    fn takes_as_value(&self, arg: &str, only_positionals: bool) -> bool {
        only_positionals || matches!(self.classify(arg), Kind::Positional)
    }

    /// `parser.parse_args(argv)`.
    pub fn parse(&self, argv: &[String]) -> Outcome {
        let mut matches = Matches::default();
        let mut positionals: Vec<String> = Vec::new();
        let mut extras: Vec<String> = Vec::new();
        let mut only_positionals = false;
        let mut i = 0;
        while i < argv.len() {
            let arg = &argv[i];
            i += 1;
            if !only_positionals && arg == "--" {
                only_positionals = true;
                continue;
            }
            let kind = if only_positionals {
                Kind::Positional
            } else {
                self.classify(arg)
            };
            let opt = match kind {
                Kind::Positional => {
                    if positionals.len() < self.positionals.len() {
                        positionals.push(arg.clone());
                    } else {
                        extras.push(arg.clone());
                    }
                    continue;
                }
                Kind::Unknown => {
                    extras.push(arg.clone());
                    continue;
                }
                Kind::Error(message) => return self.error(&message),
                Kind::Option(opt, explicit) => (opt, explicit),
            };
            let (opt, explicit) = opt;
            let name = opt.strings.join("/");
            match opt.action {
                Action::Help => {
                    return Outcome::Exit {
                        stdout: self.help.clone(),
                        stderr: String::new(),
                        code: 0,
                    };
                }
                Action::Flag => {
                    if let Some(v) = explicit.filter(|v| !v.is_empty() || arg.contains('=')) {
                        return self.error(&format!(
                            "argument {name}: ignored explicit argument {}",
                            str_repr(&v)
                        ));
                    }
                    matches.flags.push(opt.dest);
                }
                Action::Value | Action::Values => {
                    let mut taken = Vec::new();
                    if let Some(v) = explicit.filter(|v| !v.is_empty() || arg.contains('=')) {
                        taken.push(v);
                    } else {
                        while i < argv.len() && self.takes_as_value(&argv[i], only_positionals) {
                            if !only_positionals && argv[i] == "--" {
                                break;
                            }
                            taken.push(argv[i].clone());
                            i += 1;
                            if opt.action == Action::Value {
                                break;
                            }
                        }
                    }
                    if let Some(check) = self.check
                        && let Some(message) = taken.iter().find_map(|v| check(opt.dest, v))
                    {
                        return self.error(&format!("argument {name}: {message}"));
                    }
                    if taken.is_empty() {
                        let want = if opt.action == Action::Value {
                            "expected one argument"
                        } else {
                            "expected at least one argument"
                        };
                        return self.error(&format!("argument {name}: {want}"));
                    }
                    matches.values.push((opt.dest, taken));
                }
            }
        }
        if positionals.len() < self.positionals.len() {
            let missing = self.positionals[positionals.len()..].join(", ");
            return self.error(&format!("the following arguments are required: {missing}"));
        }
        if !extras.is_empty() {
            return self.error(&format!("unrecognized arguments: {}", extras.join(" ")));
        }
        for (dest, value) in self.positionals.iter().zip(positionals) {
            matches.values.push((dest, vec![value]));
        }
        Outcome::Parsed(matches)
    }
}
