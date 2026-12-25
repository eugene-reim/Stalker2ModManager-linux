fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(stalker2mm_lib::PAYLOAD_ARG)) {
        if let Err(e) = stalker2mm_lib::exec_payload() {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
        return;
    }
    if stalker2mm_lib::is_cli_invocation() {
        if let Err(e) = stalker2mm_lib::run_cli() {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
        return;
    }
    stalker2mm_lib::run()
}
