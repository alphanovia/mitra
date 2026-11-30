//! control-server: serves the assistant over TCP with the fake world
//! (no real network to any model).
//!
//! Usage: control-server [--addr 127.0.0.1:7878] [--data ./data | --memory]

use assistant_control::config::Settings;
use assistant_control::fake::FakeWorld;
use assistant_control::net::serve;
use assistant_control::server::Server;
use assistant_control::world::SystemClock;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;

fn main() {
    let mut addr = "127.0.0.1:7878".to_string();
    let mut data: Option<PathBuf> = Some(PathBuf::from("data"));
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--addr" => addr = args.next().expect("--addr needs a value"),
            "--data" => data = Some(PathBuf::from(args.next().expect("--data needs a value"))),
            "--memory" => data = None,
            "-h" | "--help" => {
                println!("control-server [--addr HOST:PORT] [--data DIR | --memory]");
                return;
            }
            other => {
                eprintln!("unknown argument {other}");
                std::process::exit(2);
            }
        }
    }
    let settings = Settings::default();
    let fake = FakeWorld::new(&settings);
    let mut world = fake.world();
    world.clock = Arc::new(SystemClock);
    let workers = settings.workers;
    let server = match Server::open(settings, world, data.as_deref()) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cannot open the store: {e}");
            std::process::exit(1);
        }
    };
    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("cannot listen on {addr}: {e}");
            std::process::exit(1);
        }
    };
    server.spawn_workers(workers);
    eprintln!("control-server listening on {addr} (fake world; store: {})", data.map(|d| d.display().to_string()).unwrap_or("memory".into()));
    eprintln!("fixture tokens: alice phone tok-alice-phone-7f3a9c, bob cli tok-bob-cli-2b81e0, wearable tok-wearable-c4d5e6, dave phone (household 2) tok-dave-phone-91aa07");
    if let Err(e) = serve(server, listener) {
        eprintln!("server stopped: {e}");
        std::process::exit(1);
    }
}
