/*
 * Copyright (c) 2023 anatawa12 and other contributors
 * SPDX-License-Identifier: MPL-2.0
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org.
 */

use crate::utils::cli;
use anyhow::*;
use std::ffi::OsString;

mod alcom_updater_json;
mod build_alcom;
mod bundle_alcom;
mod check_static_link;
mod dev_alcom;
mod sign_alcom_app;
mod sign_alcom_updater;
mod utils;

trait Command {
    fn run(self) -> Result<i32>;
}

macro_rules! commands_def {
    (
        $(
        $name: ident = $module: ident;
        )*
    ) => {
        enum Commands {
            $($name($module::Command),)*
        }

        impl Commands {
            /// Parses the command line. This exits the process on error or `--help`.
            fn parse(args: impl IntoIterator<Item = OsString>) -> Self {
                let mut args = args.into_iter();
                let Some(name) = args.next() else {
                    eprintln!("error: a subcommand is required\n\n{}", cli::render_top_help(&Self::summaries()));
                    std::process::exit(2);
                };

                $(
                if name == <$module::Command as cli::Args>::spec().name {
                    return Commands::$name(cli::parse_or_exit(args));
                }
                )*

                if name == "-h" || name == "--help" {
                    Self::print_top_help();
                }

                eprintln!(
                    "error: unrecognized subcommand '{}'\n\n{}",
                    name.to_string_lossy(),
                    cli::render_top_help(&Self::summaries()),
                );
                std::process::exit(2);
            }

            fn print_top_help() -> ! {
                print!("{}", cli::render_top_help(&Self::summaries()));
                std::process::exit(0);
            }

            fn summaries() -> Vec<(&'static str, String)> {
                vec![$({
                    let spec = <$module::Command as cli::Args>::spec();
                    (spec.name, cli::summary(spec))
                },)*]
            }
        }

        impl Command for Commands {
            fn run(self) -> Result<i32> {
                match self {
                    $(Commands::$name(cmd) => Command::run(cmd),)*
                }
            }
        }
    };
}

commands_def! {
    CheckStaticLink = check_static_link;
    AlcomUpdaterJson = alcom_updater_json;
    BuildAlcom = build_alcom;
    BundleAlcom = bundle_alcom;
    DevAlcom = dev_alcom;
    SignAlcomApp = sign_alcom_app;
    SignAlcomUpdater = sign_alcom_updater;
}

fn main() -> Result<()> {
    let command = Commands::parse(std::env::args_os().skip(1));
    std::process::exit(command.run()?);
}
