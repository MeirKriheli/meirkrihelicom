fn main() {
    if let Err(error) = meirkriheli::cli::run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
