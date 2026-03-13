use clap::Parser;

mod bd;
mod server;

#[derive(Parser, Debug)]
#[command(name = "ramiel-web", about = "Ramiel web companion server")]
struct Args {
    /// Port to listen on
    #[arg(short, long, default_value_t = 7654)]
    port: u16,

    /// Directory to run bd commands from
    #[arg(short, long, default_value = ".")]
    dir: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();

    println!(
        "Starting ramiel-web on http://0.0.0.0:{} (dir: {})",
        args.port, args.dir
    );

    server::run(args.port, args.dir).await
}
