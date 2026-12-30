#![forbid(unsafe_code)]

fn main() {
    let mut open_launcher = false;
    let mut open_overview = false;
    let mut socket: Option<String> = None;
    let mut unknown: Vec<String> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--launcher" => open_launcher = true,
            "--overview" => open_overview = true,
            "--socket" => match args.next() {
                Some(value) => socket = Some(value),
                None => {
                    eprintln!("satuk-shell: --socket needs a path");
                    std::process::exit(2);
                }
            },
            other => unknown.push(other.to_string()),
        }
    }
    if !unknown.is_empty() {
        for arg in &unknown {
            eprintln!("satuk-shell: unknown option {arg}");
        }
        eprintln!("satuk-shell: usage: satuk-shell [--launcher] [--overview] [--socket <path>]");
        std::process::exit(2);
    }
    std::process::exit(satukshell::panel::run(
        open_launcher,
        open_overview,
        socket.as_deref(),
    ));
}
