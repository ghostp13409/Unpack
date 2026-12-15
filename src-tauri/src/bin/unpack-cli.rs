//! The console `unpack` command. The app itself is a window program, so
//! terminals and Claude Code sessions use this one to read and write the record.

fn main() {
    std::process::exit(unpack_lib::cli::main_from_env());
}
