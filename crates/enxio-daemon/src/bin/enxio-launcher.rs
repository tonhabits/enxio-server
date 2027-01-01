fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(enxio_daemon::run_launcher(&args));
}
