use std::error::Error;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, fs};

use homemesh::client::{Event, run};
use homemesh::crypto::{decode_key, encode_key};
use homemesh::session::Client;
use serde::Deserialize;

use crate::adapter::Adapter;
use crate::identity;

const CONFIG_TEMPLATE: &str = "\
# Address of the HomeMesh Gateway.
gateway = \"vpn.example.com:51900\"
# Public key of the Gateway, 64 hexadecimal digits.
gateway_key = \"\"
";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    gateway: String,
    gateway_key: String,
}

pub fn main() -> ExitCode {
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn start() -> Result<(), Box<dyn Error>> {
    let directory = match env::args_os().nth(1) {
        Some(directory) => PathBuf::from(directory),
        None => PathBuf::from(env::var_os("APPDATA").ok_or("APPDATA is not set")?).join("HomeMesh"),
    };
    fs::create_dir_all(&directory)?;

    let keys = identity::load_or_create(&directory.join("identity.key"))?;
    println!("Public key of this device: {}", encode_key(&keys.public));

    let config = load_config(&directory.join("client.toml"))?;
    let gateway_key = decode_key(&config.gateway_key)
        .ok_or("gateway_key in client.toml must be 64 hexadecimal digits")?;

    let (mut adapter, packets) = Adapter::create().map_err(|error| match error.kind() {
        ErrorKind::PermissionDenied => "run the client as administrator".to_string(),
        _ => format!("cannot create the virtual interface: {error}"),
    })?;

    println!("Connecting to {}", config.gateway);
    let session = Client::new(keys, gateway_key);
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(run(&config.gateway, session, packets, |event| {
            handle(event, &mut adapter)
        }));
    Ok(())
}

fn load_config(path: &Path) -> Result<Config, Box<dyn Error>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(toml::from_str(&text)?),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            fs::write(path, CONFIG_TEMPLATE)?;
            Err(format!("fill in {} and start the client again", path.display()).into())
        }
        Err(error) => Err(error.into()),
    }
}

fn handle(event: Event, adapter: &mut Adapter) {
    match event {
        Event::Connected(config) => {
            println!("Connected, virtual IP {}", config.virtual_ip);
            if let Err(error) = adapter.apply(&config) {
                eprintln!("Cannot apply the network settings: {error}");
            }
        }
        Event::Disconnected => {
            println!("Connection lost, reconnecting");
            // The servers are behind the tunnel, and names must resolve without it.
            if let Err(error) = adapter.set_dns_servers(&[]) {
                eprintln!("Cannot reset the DNS servers: {error}");
            }
        }
        Event::Error(error) => println!("Network error: {error}"),
        Event::Packet(packet) => adapter.deliver(&packet),
    }
}
