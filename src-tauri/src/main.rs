fn main() {
    if stalker2mm_lib::is_cli_invocation() {
        if let Err(e) = stalker2mm_lib::run_cli() {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
        return;
    }
    stalker2mm_lib::run()
}
