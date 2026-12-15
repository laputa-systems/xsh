use std::process::ExitCode;

#[cfg(feature = "laputa-asterinas")]
mod xshi;

#[cfg(feature = "laputa-asterinas")]
pub fn main() -> ExitCode {
    xshi::app::main()
}

#[cfg(not(feature = "laputa-asterinas"))]
pub fn main() -> ExitCode {
    xshi::stub_main()
}
