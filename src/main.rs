#![forbid(unsafe_code)]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let open_launcher = args.iter().any(|arg| arg == "--launcher");
    let unknown: Vec<&String> = args.iter().filter(|arg| *arg != "--launcher").collect();
    if !unknown.is_empty() {
        for arg in unknown {
            eprintln!("satuk-shell: unknown option {arg}");
        }
        eprintln!("satuk-shell: usage: satuk-shell [--launcher]");
        std::process::exit(2);
    }
    std::process::exit(satukshell::panel::run(open_launcher));
}
