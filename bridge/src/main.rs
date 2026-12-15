//! clickwing-mcp: Claude Code starts it as its MCP server, `clickwing`, with the session's
//! token file as its one argument. It connects to `bridge.sock` beside that file, sends the
//! token, then copies bytes both ways until either side closes. It holds no logic: every
//! check, and every MCP answer, is the core's (spec: boundary rule 2).

use std::io::{self, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;
use std::{env, fs, thread};

fn main() -> ExitCode {
    let Some(token_file) = env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: clickwing-mcp <token file>");
        return ExitCode::FAILURE;
    };
    match relay(token_file) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("clickwing-mcp: {e}");
            ExitCode::FAILURE
        }
    }
}

fn relay(token_file: PathBuf) -> io::Result<()> {
    let token = fs::read_to_string(&token_file)?;
    let mut core = UnixStream::connect(token_file.with_file_name("bridge.sock"))?;
    writeln!(core, "{}", token.trim())?;
    let mut to_core = core.try_clone()?;
    thread::spawn(move || {
        let _ = io::copy(&mut io::stdin().lock(), &mut to_core);
        let _ = to_core.shutdown(Shutdown::Write);
    });
    io::copy(&mut core, &mut io::stdout().lock())?;
    Ok(())
}
