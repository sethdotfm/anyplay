use anyplay_app::cli::{Cli, USAGE};

fn main() {
    let cli = match Cli::parse(std::env::args().skip(1)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("anyplay: {e}\n{USAGE}");
            std::process::exit(2);
        }
    };
    std::process::exit(anyplay_app::app::run(cli));
}
