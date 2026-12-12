/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

//! A tiny command line argument parser for xtask.
//!
//! added as a replacement of `clap`, which pulls in several crates slows build.

use std::ffi::{OsStr, OsString};
use std::fmt::Write as _;
use std::path::PathBuf;

/// The description of the command line interface of a command.
pub struct Spec {
    /// The name of the subcommand.
    pub name: &'static str,
    /// The description of the command. The first line is used as a summary.
    pub about: &'static str,
    /// The list of options. This is a list of lists to share options between commands.
    pub options: &'static [&'static [Opt]],
    /// The list of positional arguments. Only the last one can take multiple values.
    pub positionals: &'static [Positional],
}

/// A value that can be passed to an option.
pub struct PossibleValue {
    pub name: &'static str,
    pub doc: &'static str,
    pub hidden: bool,
}

/// The definition of an option.
#[derive(Clone, Copy)]
pub struct Opt {
    long: &'static str,
    /// The name of the value. This is empty if the option is a flag.
    value_name: &'static str,
    doc: &'static str,
    default: Option<&'static str>,
    env: Option<&'static str>,
    negatable: bool,
    hidden: bool,
    delimiter: Option<char>,
    possible_values: &'static [PossibleValue],
}

impl Opt {
    const fn new(long: &'static str, value_name: &'static str, doc: &'static str) -> Self {
        Self {
            long,
            value_name,
            doc,
            default: None,
            env: None,
            negatable: false,
            hidden: false,
            delimiter: None,
            possible_values: &[],
        }
    }

    /// `--long`. A boolean option that does not take a value.
    pub const fn flag(long: &'static str, doc: &'static str) -> Self {
        Self::new(long, "", doc)
    }

    /// `--long <VALUE>`. An option that takes a value.
    pub const fn value(long: &'static str, value_name: &'static str, doc: &'static str) -> Self {
        Self::new(long, value_name, doc)
    }

    /// The value used when the option is not specified.
    pub const fn default(self, default: &'static str) -> Self {
        Self {
            default: Some(default),
            ..self
        }
    }

    /// Reads the value from the environment variable if the option is not specified.
    pub const fn env(self, env: &'static str) -> Self {
        Self {
            env: Some(env),
            ..self
        }
    }

    /// Also accepts `--no-long` for the flag. Read the result with [`Matches::toggle`].
    pub const fn negatable(self) -> Self {
        Self {
            negatable: true,
            ..self
        }
    }

    /// Hides the option from `--help`.
    pub const fn hidden(self) -> Self {
        Self {
            hidden: true,
            ..self
        }
    }

    /// Splits the value with the delimiter. The option can be specified multiple times.
    pub const fn delimiter(self, delimiter: char) -> Self {
        Self {
            delimiter: Some(delimiter),
            ..self
        }
    }

    /// The list of values shown in `--help`.
    pub const fn possible_values(self, possible_values: &'static [PossibleValue]) -> Self {
        Self {
            possible_values,
            ..self
        }
    }

    fn takes_value(&self) -> bool {
        !self.value_name.is_empty()
    }

    fn display(&self) -> String {
        match self.takes_value() {
            true => format!("--{} <{}>", self.long, self.value_name),
            false if self.negatable => format!("--[no-]{}", self.long),
            false => format!("--{}", self.long),
        }
    }
}

/// The definition of a positional argument.
#[derive(Clone, Copy)]
pub struct Positional {
    name: &'static str,
    doc: &'static str,
    required: bool,
    multiple: bool,
}

impl Positional {
    /// `<NAME>`
    pub const fn required(name: &'static str, doc: &'static str) -> Self {
        Self {
            name,
            doc,
            required: true,
            multiple: false,
        }
    }

    /// `[NAME]...`
    pub const fn many(name: &'static str, doc: &'static str) -> Self {
        Self {
            name,
            doc,
            required: false,
            multiple: true,
        }
    }

    fn display(&self) -> String {
        let name = self.name;
        match (self.required, self.multiple) {
            (true, false) => format!("<{name}>"),
            (false, false) => format!("[{name}]"),
            (true, true) => format!("<{name}>..."),
            (false, true) => format!("[{name}]..."),
        }
    }
}

/// Defines a list of [`Opt`] with doc comments as the description of the options.
///
/// ```ignore
/// cli::options! {
///     /// Target triple of the build.
///     value("target", "TRIPLE");
///     /// Enable verbose output.
///     flag("verbose");
///     /// The profile. dev by default.
///     value("profile", "PROFILE").default("dev");
///     flag("no-color").hidden();
/// }
/// ```
macro_rules! options {
    (
        $(
            $(#[doc = $doc:literal])*
            $kind:ident($($arg:expr),* $(,)?) $(.$method:ident($($marg:expr),* $(,)?))*;
        )*
    ) => {
        &[$(
            $crate::utils::cli::Opt::$kind($($arg,)* concat!($($doc, "\n"),*))
                $(.$method($($marg),*))*,
        )*]
    };
}

/// Concatenates doc comments into a string, for [`Spec::about`].
macro_rules! about {
    ($(#[doc = $doc:literal])*) => {
        concat!($($doc, "\n"),*)
    };
}

/// Defines an enum whose variants are selected by name on the command line.
macro_rules! value_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $enum:ident {
            $(
                $(#[doc = $doc:literal])*
                $(#[hidden$($hidden:tt)?])?
                $variant:ident = $name:literal,
            )*
        }
    ) => {
        $(#[$meta])*
        $vis enum $enum {
            $($(#[doc = $doc])* $variant,)*
        }

        impl $enum {
            /// The possible values in declaration order.
            $vis const VALUES: &'static [$crate::utils::cli::PossibleValue] = &[
                $($crate::utils::cli::PossibleValue {
                    name: $name,
                    doc: concat!($($doc, "\n"),*),
                    hidden: false $(|| true $($hidden)?)?,
                },)*
            ];
        }

        impl $crate::utils::cli::FromArg for $enum {
            fn from_arg(value: &::std::ffi::OsStr) -> Result<Self, String> {
                value
                    .to_str()
                    .and_then(|value| {
                        Self::VALUES
                            .iter()
                            .zip([$(Self::$variant),*])
                            .find_map(|(possible, kind)| (possible.name == value).then_some(kind))
                    })
                    .ok_or_else(|| {
                        let names = Self::VALUES
                            .iter()
                            .filter(|possible| !possible.hidden)
                            .map(|possible| possible.name)
                            .collect::<Vec<_>>();
                        format!("possible values: {}", names.join(", "))
                    })
            }
        }
    };
}

pub(crate) use about;
pub(crate) use options;
pub(crate) use value_enum;

#[derive(Debug)]
pub enum Error {
    /// `--help` was requested.
    Help,
    /// The command line is invalid. The message is shown to the user.
    Usage(String),
}

impl Error {
    pub fn usage(message: impl Into<String>) -> Self {
        Error::Usage(message.into())
    }
}

/// A command that can be parsed from command line arguments.
pub trait Args: Sized {
    fn spec() -> &'static Spec;
    fn from_matches(matches: &Matches) -> Result<Self, Error>;
}

pub trait FromArg: Sized {
    fn from_arg(value: &OsStr) -> Result<Self, String>;
}

impl FromArg for String {
    fn from_arg(value: &OsStr) -> Result<Self, String> {
        value
            .to_str()
            .map(str::to_owned)
            .ok_or_else(|| "invalid UTF-8".to_owned())
    }
}

impl FromArg for PathBuf {
    fn from_arg(value: &OsStr) -> Result<Self, String> {
        Ok(PathBuf::from(value))
    }
}

/// The result of parsing command line arguments.
pub struct Matches {
    spec: &'static Spec,
    /// The occurrences of options in the order of the command line.
    options: Vec<(&'static str, Option<OsString>)>,
    /// The positional arguments with the name of the definition.
    positionals: Vec<(&'static str, OsString)>,
}

impl Matches {
    fn find_opt(&self, long: &str) -> &'static Opt {
        find_opt(self.spec, long).unwrap_or_else(|| panic!("unknown option: --{long}"))
    }

    /// Returns true if the flag is specified.
    pub fn flag(&self, long: &str) -> bool {
        self.options.iter().any(|(name, _)| *name == long)
    }

    /// Returns whether the negatable flag is enabled: the last of `--long` and `--no-long` wins.
    /// Returns `default` if neither is specified.
    pub fn toggle(&self, long: &str, default: bool) -> bool {
        match self.options.iter().rev().find(|(name, _)| *name == long) {
            Some((_, negated)) => negated.is_none(),
            None => default,
        }
    }

    /// Returns the value of the option if specified. The last one wins.
    pub fn value<T: FromArg>(&self, long: &str) -> Result<Option<T>, Error> {
        let opt = self.find_opt(long);
        let value = match self.options.iter().rev().find(|(name, _)| *name == long) {
            Some((_, value)) => value.as_deref().expect("option without value"),
            None => match opt.env.and_then(std::env::var_os) {
                Some(env) => return parse_value(&opt.display(), &env).map(Some),
                None => match opt.default {
                    Some(default) => OsStr::new(default),
                    None => return Ok(None),
                },
            },
        };
        parse_value(&opt.display(), value).map(Some)
    }

    /// Returns the value of the option, or an error if the option is not specified.
    pub fn required_value<T: FromArg>(&self, long: &str) -> Result<T, Error> {
        self.value(long)?.ok_or_else(|| {
            Error::usage(format!(
                "the following required argument was not provided: {}",
                self.find_opt(long).display()
            ))
        })
    }

    /// Returns all values of the option.
    pub fn values<T: FromArg>(&self, long: &str) -> Result<Vec<T>, Error> {
        let display = self.find_opt(long).display();
        self.options
            .iter()
            .filter(|(name, _)| *name == long)
            .map(|(_, value)| parse_value(&display, value.as_deref().expect("no value")))
            .collect()
    }

    /// Returns the value of the positional argument, or an error if it is not specified.
    pub fn required_positional<T: FromArg>(&self, name: &str) -> Result<T, Error> {
        match self.positionals_raw(name).next() {
            Some(value) => parse_value(&format!("<{name}>"), value),
            None => Err(Error::usage(format!(
                "the following required argument was not provided: <{name}>"
            ))),
        }
    }

    /// Returns all values of the positional argument.
    pub fn positionals<T: FromArg>(&self, name: &str) -> Result<Vec<T>, Error> {
        self.positionals_raw(name)
            .map(|value| parse_value(&format!("<{name}>"), value))
            .collect()
    }

    fn positionals_raw<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a OsStr> {
        self.positionals
            .iter()
            .filter(move |(n, _)| *n == name)
            .map(|(_, value)| value.as_os_str())
    }
}

fn parse_value<T: FromArg>(display: &str, value: &OsStr) -> Result<T, Error> {
    T::from_arg(value).map_err(|reason| {
        Error::usage(format!(
            "invalid value '{}' for '{display}': {reason}",
            value.to_string_lossy()
        ))
    })
}

fn find_opt(spec: &'static Spec, long: &str) -> Option<&'static Opt> {
    spec.options
        .iter()
        .flat_map(|x| x.iter())
        .find(|opt| opt.long == long)
}

/// Parses the arguments of the command.
pub fn try_parse<A: Args>(args: impl IntoIterator<Item = OsString>) -> Result<A, Error> {
    let matches = parse_matches(A::spec(), args)?;
    A::from_matches(&matches)
}

/// Parses the arguments of the command. This prints the message and exits on `--help` or error.
pub fn parse_or_exit<A: Args>(args: impl IntoIterator<Item = OsString>) -> A {
    match try_parse::<A>(args) {
        Ok(args) => args,
        Err(Error::Help) => {
            print!("{}", render_help(A::spec()));
            std::process::exit(0);
        }
        Err(Error::Usage(message)) => {
            let usage = render_usage(A::spec());
            eprintln!("error: {message}\n\n{usage}\n\nFor more information, try '--help'.");
            std::process::exit(2);
        }
    }
}

fn parse_matches(
    spec: &'static Spec,
    args: impl IntoIterator<Item = OsString>,
) -> Result<Matches, Error> {
    use lexopt::Arg::{Long, Short, Value};

    let mut options = Vec::new();
    let mut positionals = Vec::new();

    let mut parser = lexopt::Parser::from_args(args);
    while let Some(arg) = parser.next().map_err(|e| Error::usage(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => return Err(Error::Help),
            Short(c) => return Err(Error::usage(format!("unexpected argument '-{c}' found"))),
            Long(long) => {
                let negated_opt = long
                    .strip_prefix("no-")
                    .and_then(|long| find_opt(spec, long))
                    .filter(|opt| opt.negatable);
                let (opt, negated) = match (find_opt(spec, long), negated_opt) {
                    (Some(opt), _) => (opt, false),
                    (None, Some(opt)) => (opt, true),
                    (None, None) => {
                        return Err(Error::usage(format!(
                            "unexpected argument '--{long}' found"
                        )));
                    }
                };
                if !opt.takes_value() {
                    // a negated flag is recorded with an (empty) value
                    options.push((opt.long, negated.then(OsString::new)));
                    continue;
                }
                let value = parser.value().map_err(|_| {
                    Error::usage(format!(
                        "a value is required for '{}' but none was supplied",
                        opt.display()
                    ))
                })?;
                match (opt.delimiter, value.to_str()) {
                    (Some(delimiter), Some(value)) => {
                        for part in value.split(delimiter) {
                            options.push((opt.long, Some(OsString::from(part))));
                        }
                    }
                    _ => options.push((opt.long, Some(value))),
                }
            }
            Value(value) => {
                // Only the last positional argument can take multiple values, so the n-th value
                // belongs to the n-th definition, or the last definition if that takes multiple values.
                let Some(target) = spec
                    .positionals
                    .get(positionals.len())
                    .or_else(|| spec.positionals.last().filter(|p| p.multiple))
                else {
                    return Err(Error::usage(format!(
                        "unexpected argument '{}' found",
                        value.display()
                    )));
                };
                positionals.push((target.name, value));
            }
        }
    }

    Ok(Matches {
        spec,
        options,
        positionals,
    })
}

fn render_usage(spec: &Spec) -> String {
    let mut usage = format!("Usage: cargo xtask {} [OPTIONS]", spec.name);
    for positional in spec.positionals {
        write!(usage, " {}", positional.display()).unwrap();
    }
    usage
}

/// Removes the leading space of each line of doc comments.
fn dedent(doc: &str) -> String {
    let lines = doc
        .lines()
        .map(|line| line.strip_prefix(' ').unwrap_or(line));
    lines.collect::<Vec<_>>().join("\n").trim().to_owned()
}

/// Returns the first line of the description of the command.
pub fn summary(spec: &Spec) -> String {
    dedent(spec.about).lines().next().unwrap_or("").to_owned()
}

/// Renders the text for `--help`.
pub fn render_help(spec: &Spec) -> String {
    let mut help = String::new();
    writeln!(help, "{}\n", dedent(spec.about)).unwrap();
    writeln!(help, "{}", render_usage(spec)).unwrap();

    if !spec.positionals.is_empty() {
        writeln!(help, "\nArguments:").unwrap();
        for positional in spec.positionals {
            writeln!(help, "  {}", positional.display()).unwrap();
            write_doc(&mut help, positional.doc);
        }
    }

    writeln!(help, "\nOptions:").unwrap();
    for opt in spec.options.iter().flat_map(|x| x.iter()) {
        if opt.hidden {
            continue;
        }
        writeln!(help, "      {}", opt.display()).unwrap();
        write_doc(&mut help, opt.doc);
        let mut notes = Vec::new();
        notes.extend(opt.env.map(|env| format!("[env: {env}]")));
        notes.extend(opt.default.map(|default| format!("[default: {default}]")));
        if !notes.is_empty() {
            if !opt.doc.is_empty() {
                help.push('\n');
            }
            writeln!(help, "          {}", notes.join(" ")).unwrap();
        }
        let possible_values = opt.possible_values.iter().filter(|v| !v.hidden);
        if possible_values.clone().next().is_some() {
            writeln!(help, "\n          Possible values:").unwrap();
            for value in possible_values {
                let doc = dedent(value.doc);
                let mut lines = doc.lines();
                match lines.next() {
                    Some(first) => writeln!(help, "          - {}: {first}", value.name).unwrap(),
                    None => writeln!(help, "          - {}", value.name).unwrap(),
                }
                for line in lines {
                    match line.is_empty() {
                        true => help.push('\n'),
                        false => writeln!(help, "            {line}").unwrap(),
                    }
                }
            }
        }
    }
    writeln!(help, "  -h, --help\n          Print help").unwrap();
    help
}

fn write_doc(out: &mut String, doc: &str) {
    for line in dedent(doc).lines() {
        match line.is_empty() {
            true => out.push('\n'),
            false => writeln!(out, "          {line}").unwrap(),
        }
    }
}

/// Renders the text for `--help` of the top level.
pub fn render_top_help(commands: &[(&str, String)]) -> String {
    let mut help = String::from("Usage: cargo xtask <COMMAND>\n\nCommands:\n");
    let width = commands
        .iter()
        .map(|(name, _)| name.len())
        .max()
        .unwrap_or(0);
    for (name, summary) in commands {
        writeln!(help, "  {name:width$}  {summary}").unwrap();
    }
    help.push_str("\nOptions:\n  -h, --help\n          Print help\n");
    help
}
