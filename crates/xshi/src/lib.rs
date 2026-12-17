#[cfg(feature = "laputa-asterinas")]
pub mod xshi;

#[cfg(feature = "laputa-asterinas")]
pub use xshi::app;
#[cfg(feature = "laputa-asterinas")]
pub use xshi::interactive;
#[cfg(feature = "laputa-asterinas")]
pub use xshi::interactive::{
    OneCommandOptions, RunOptions, check_source, run, run_one_command,
    run_one_command_with_options, run_with_options,
};

#[cfg(not(feature = "laputa-asterinas"))]
use std::process::ExitCode;

#[cfg(not(feature = "laputa-asterinas"))]
pub fn stub_main() -> ExitCode {
    use std::io::Write;
    let mut args = std::env::args_os().skip(1);
    let flag = args.next();
    if flag.as_deref().is_some_and(|flag| flag == "-V" || flag == "--version") && args.next().is_none() {
        let version = concat!("xshi ", env!("CARGO_PKG_VERSION"), "\n");
        return if std::io::stdout().write_all(version.as_bytes()).is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    let message = "xshi: disabled — build with the laputa-asterinas feature to enable the interactive shell\n";
    let output = std::io::stderr().write_all(message.as_bytes());
    let help = flag.is_some_and(|flag| flag == "-h" || flag == "--help");
    if help && output.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
