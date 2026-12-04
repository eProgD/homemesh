use std::error::Error;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;
use std::{env, fs};

use homemesh::crypto::encode_key;
use homemesh::gateway::run;
use homemesh::session::Gateway;
use homemesh::transport::UdpServer;

use crate::adapter::Adapter;
use crate::{config, identity};

const PORT: u16 = 51900;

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
    let arguments: Vec<_> = env::args_os().skip(1).collect();
    let [config_path, key_path] = arguments.as_slice() else {
        return Err("usage: gateway <settings file> <key file>".into());
    };

    let keys = identity::load_or_create(Path::new(key_path))?;
    println!("Public key of this Gateway: {}", encode_key(&keys.public));

    let config_path = Path::new(config_path);
    let devices = fs::read_to_string(config_path)
        .map_err(Into::into)
        .and_then(|text| config::parse(&text))
        .map_err(|error| format!("{}: {error}", config_path.display()))?;
    println!("Devices: {}", devices.len());
    let session = Gateway::new(keys, devices, Instant::now())?;

    let (adapter, packets) =
        Adapter::create().map_err(|error| format!("cannot create the interface: {error}"))?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let address = SocketAddr::from((Ipv4Addr::UNSPECIFIED, PORT));
            let server = UdpServer::bind(address).await?;
            println!("Listening on UDP port {PORT}");
            run(&server, session, packets, |packet| adapter.deliver(&packet)).await
        })?;
    Err("the virtual interface failed".into())
}
