//! Command-line argument parsing for GPUi Shell.

const USAGE: &str = "\
Usage: gpuishell [OPTIONS]

With no option, start the shell.

  -i, --input <TEXT>    Open the launcher with this text
      --toggle <NAME>   Open or close a panel of the running shell
      --validate        Check the config files, then exit
  -h, --help            Show this text";

/// Command-line arguments.
pub struct Args {
    /// Optional input to prefill in the launcher.
    pub input: Option<String>,
    /// Parse the config files, report, and exit without starting the shell.
    pub validate: bool,
    /// Open or close a panel, show an OSD or start a capture in the running shell.
    pub toggle: Option<crate::ipc::Toggle>,
}

impl Args {
    /// Parse command-line arguments from `std::env::args()`.
    pub fn parse() -> Self {
        let args: Vec<String> = std::env::args().collect();
        let mut input = None;
        let mut validate = false;
        let mut toggle = None;

        let mut i = 1;
        while i < args.len() {
            if args[i] == "--input" || args[i] == "-i" {
                if i + 1 < args.len() {
                    input = Some(args[i + 1].clone());
                    i += 2;
                } else {
                    eprintln!("Error: --input requires a value");
                    std::process::exit(1);
                }
            } else if args[i] == "--toggle" {
                let names = crate::ipc::Toggle::names();
                match args.get(i + 1).map(|name| name.parse()) {
                    Some(Ok(target)) => toggle = Some(target),
                    _ => {
                        eprintln!("Error: --toggle takes one of: {names}");
                        std::process::exit(1);
                    }
                }
                i += 2;
            } else if args[i] == services::capture::QR_WORKER_ARG {
                let done = services::capture::qr_worker();
                std::process::exit(if done.is_ok() { 0 } else { 1 });
            } else if args[i] == "--validate" {
                validate = true;
                i += 1;
            } else if args[i] == "--help" || args[i] == "-h" {
                println!("{USAGE}");
                std::process::exit(0);
            } else {
                eprintln!("Error: unknown option {:?}\n\n{USAGE}", args[i]);
                std::process::exit(1);
            }
        }

        Args {
            input,
            validate,
            toggle,
        }
    }
}
