//! Standalone LAN authority. No desktop worker, local pilot or renderer.
use astral_explorers::{
    craft::load_parts,
    pilot::multiplayer::lan::{Listener, PORT},
};
use std::{
    env, io,
    net::{Ipv4Addr, SocketAddrV4},
    process::ExitCode,
};

const USAGE: &str = "Usage: astral-server [--bind IPv4[:PORT]]";

fn address(args: &[String]) -> Result<Option<SocketAddrV4>, &'static str> {
    match args {
        [] => Ok(Some(SocketAddrV4::new(Ipv4Addr::LOCALHOST, PORT))),
        [flag] if flag == "-h" || flag == "--help" => Ok(None),
        [flag, value] if flag == "--bind" => value
            .parse::<SocketAddrV4>()
            .or_else(|_| value.parse().map(|ip| SocketAddrV4::new(ip, PORT)))
            .map(Some)
            .map_err(|_| "Expected an IPv4 address with an optional port"),
        _ => Err("Unexpected or missing argument"),
    }
}

fn run(bind: SocketAddrV4) -> io::Result<()> {
    load_parts().map_err(io::Error::other)?;
    let listener = Listener::bind(bind.into())
        .map_err(|err| io::Error::new(err.kind(), format!("Cannot listen on {bind} ({err})")))?;
    println!("Listening on {}", listener.address()?);
    eprintln!("Waiting for the first pilot. Use a trusted network. Ctrl+C ends the session.");
    listener.serve()
}

fn main() -> ExitCode {
    let args = env::args().skip(1).collect::<Vec<_>>();
    match address(&args) {
        Ok(None) => {
            println!(
                "{USAGE}\nDefaults to 127.0.0.1:{PORT}. Bind a trusted LAN address to let other computers join."
            );
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}\n{USAGE}");
            ExitCode::from(2)
        }
        Ok(Some(bind)) => match run(bind) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("Server error: {err}");
                ExitCode::FAILURE
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_defaults_to_loopback_and_accepts_an_explicit_lan_interface() {
        assert_eq!(
            address(&[]).unwrap().unwrap().to_string(),
            "127.0.0.1:47655"
        );
        let bind = |s: &str| address(&["--bind".into(), s.into()]);
        assert_eq!(bind("192.168.0.4").unwrap().unwrap().port(), PORT);
        assert_eq!(bind("127.0.0.1:0").unwrap().unwrap().port(), 0);
        assert_eq!(address(&["--help".into()]), Ok(None));
        assert!(address(&["--bind".into()]).is_err());
        assert!(bind("not-an-address").is_err());
        assert!(bind("127.0.0.1:65536").is_err());
    }
}
