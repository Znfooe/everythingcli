fn main() {
    std::process::exit(everythingcli::command::execute(
        std::env::args_os().collect(),
        None,
        std::io::stdin().lock(),
        std::io::stdout().lock(),
        std::io::stderr().lock(),
    ))
}
