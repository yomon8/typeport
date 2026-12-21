use crate::{
    Result, VERSION,
    auth::Device,
    input,
    platform::{self, MODE},
    server::State,
    tls::{self, Endpoint},
};
use clap::{Args, Parser, Subcommand};
use std::{
    collections::HashMap,
    net::{Ipv4Addr, SocketAddrV4},
    process::ExitCode,
    sync::{Arc, Mutex},
};
#[derive(Parser)]
#[command(
    name = "typeport",
    disable_version_flag = true,
    about = "Send reviewed phone text to your PC"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    #[arg(long, exclusive = true)]
    version: bool,
    /// Install the latest stable release and exit (use alone)
    #[arg(long, exclusive = true)]
    update: bool,
}
#[derive(Subcommand)]
enum Command {
    Serve(Serve),
    Revoke,
}
#[derive(Args)]
struct Serve {
    #[arg(long)]
    host: Option<Ipv4Addr>,
    #[arg(long,default_value="3847",value_parser=clap::value_parser!(u16).range(1..))]
    port: u16,
    /// Listen on all IPv4 interfaces with HTTPS and same-subnet checks
    #[arg(long, conflicts_with = "origin")]
    lan: bool,
    /// Exact public HTTPS origin behind a trusted proxy
    #[arg(long)]
    origin: Option<String>,
    /// Show QR codes for phone URLs
    #[arg(long)]
    qr: bool,
    /// Replace the device after successful pairing
    #[arg(long)]
    pair: bool,
}
impl Serve {
    fn address(&self) -> Result<(SocketAddrV4, Option<String>)> {
        let host = self.host.unwrap_or(if self.lan {
            Ipv4Addr::UNSPECIFIED
        } else {
            Ipv4Addr::LOCALHOST
        });
        let bind = SocketAddrV4::new(host, self.port);
        if self.lan {
            if !host.is_private() && !host.is_unspecified() {
                return Err("Use a private IPv4 address with --lan.");
            }
            return Ok((bind, None));
        }
        if !host.is_loopback() {
            return Err("Use serve --lan for non-loopback addresses.");
        }
        let Some(o) = &self.origin else {
            return Ok((bind, Some(format!("http://{bind}"))));
        };
        let o = o.strip_suffix('/').unwrap_or(o);
        let err = "Use an exact HTTPS origin without a path.";
        let uri = o.parse::<hyper::Uri>().map_err(|_| err)?;
        if !(o.starts_with("https://") || MODE == "mock" && o == "http://127.0.0.1:5173")
            || o.contains('@')
            || uri
                .authority()
                .is_none_or(|a| a.host().is_empty() || o.split_once("://").unwrap().1 != a.as_str())
        {
            return Err(err);
        }
        Ok((bind, Some(o.into())))
    }
}
fn qr(origin: &str) {
    let Ok(uri) = origin.parse::<hyper::Uri>() else {
        return;
    };
    let host = uri.host().unwrap_or("");
    if uri.scheme_str() != Some("https")
        || host.eq_ignore_ascii_case("localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
    {
        return;
    }
    let Ok(q) = qrcode::QrCode::new(format!("{origin}/")) else {
        println!("Unable to display a QR code.");
        return;
    };
    let n = q.width();
    let mut s = String::new();
    for y in (0..n + 8).step_by(2) {
        for x in 0..n + 8 {
            let black = |r: usize| {
                x >= 4
                    && r >= 4
                    && x < n + 4
                    && r < n + 4
                    && q[(x - 4, r - 4)] == qrcode::Color::Dark
            };
            s.push(match (black(y), black(y + 1)) {
                (true, true) => ' ',
                (true, false) => '▄',
                (false, true) => '▀',
                _ => '█',
            })
        }
        s.push('\n')
    }
    platform::blocks(&s)
}
fn allowed(local: Ipv4Addr, peer: Ipv4Addr, mask: Ipv4Addr) -> bool {
    if local.is_loopback() {
        peer.is_loopback()
    } else {
        local.is_private() && peer.is_private() && local & mask == peer & mask
    }
}
async fn stop() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::*;
        let mut term = signal(SignalKind::terminate()).unwrap();
        tokio::select! {_=term.recv()=>{},_=tokio::signal::ctrl_c()=>{}}
    }
    #[cfg(windows)]
    let _ = tokio::signal::ctrl_c().await;
}
async fn listen(
    args: Serve,
    bind: SocketAddrV4,
    origin: Option<String>,
    path: std::path::PathBuf,
) -> Result<()> {
    let backend = platform::Backend::init()?;
    let paste = backend.paste_supported();
    let notice = backend.startup_notice();
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .map_err(|_| "Cannot listen on this address.")?;
    let device = Device::open(path.clone(), args.pair)?;
    println!("typeport {VERSION} | mode: {MODE} | listening: {bind}");
    if let Some(msg) = notice {
        println!("{msg}");
    }
    let mut endpoints = HashMap::new();
    if let Some(origin) = origin {
        println!("Open {origin}/");
        if args.qr {
            qr(&origin)
        }
        endpoints.insert(
            *bind.ip(),
            Arc::new(Endpoint {
                mask: Ipv4Addr::LOCALHOST,
                origin,
                config: None,
            }),
        );
    } else {
        let mut ips = HashMap::new();
        for iface in if_addrs::get_if_addrs().map_err(|_| "Cannot list interfaces.")? {
            if iface.is_oper_up()
                && let if_addrs::IfAddr::V4(v) = iface.addr
                && v.ip.is_private()
                && (bind.ip().is_unspecified() || v.ip == *bind.ip())
            {
                ips.insert(v.ip, v.netmask);
            }
        }
        if bind.ip().is_unspecified() {
            if ips.is_empty() {
                println!("No private IPv4 address found.")
            }
            ips.insert(Ipv4Addr::LOCALHOST, Ipv4Addr::new(255, 0, 0, 0));
        }
        if ips.is_empty() {
            return Err("Private address unavailable.");
        }
        for (ip, mask) in ips {
            let (config, fp) = tls::prepare(path.parent().unwrap(), ip)
                .map_err(|_| "Cannot prepare HTTPS identity. Check the clock and configuration.")?;
            let origin = if args.port == 443 {
                format!("https://{ip}")
            } else {
                format!("https://{ip}:{}", args.port)
            };
            let label = if ip.is_loopback() {
                "This PC only"
            } else {
                "LAN"
            };
            println!("{label}: {origin}/\n  Certificate SHA-256: {fp}");
            if args.qr {
                qr(&origin)
            }
            endpoints.insert(
                ip,
                Arc::new(Endpoint {
                    mask,
                    origin,
                    config: Some(config),
                }),
            );
        }
    }
    #[cfg(feature = "mock")]
    println!("MOCK ONLY: no OS input or clipboard writes.");
    if let Some(c) = &device.code {
        platform::show(c)?
    } else {
        println!("Device registered. Restart with serve --pair to replace it.")
    }
    let (shutdown, stopping) = tokio::sync::watch::channel(());
    let state = State {
        stopping,
        device: Arc::new(Mutex::new(device)),
        input: input::start(backend),
        pc: hostname::get()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        paste,
    };
    println!("Ctrl+C to stop.");
    let mut tasks = tokio::task::JoinSet::new();
    let stop = stop();
    tokio::pin!(stop);
    loop {
        tokio::select! {
            _ = &mut stop => break,
            Some(_) = tasks.join_next() => {},
            accepted = listener.accept() => {
                let (socket, peer) = accepted.map_err(|_| "Listener failed.")?;
                let (Ok(std::net::SocketAddr::V4(local)), std::net::SocketAddr::V4(peer)) =
                    (socket.local_addr(), peer) else { continue };
                let Some(endpoint) = endpoints.get(local.ip()) else { continue };
                if tasks.len() < 128 && allowed(*local.ip(), *peer.ip(), endpoint.mask) {
                    tasks.spawn(tls::connect(socket, state.clone(), endpoint.clone()));
                }
            }
        }
    }
    drop(listener);
    drop(shutdown);
    let _ = tokio::time::timeout(std::time::Duration::from_secs(5), tasks.join_all()).await;
    Ok(())
}
pub fn run() -> ExitCode {
    std::hint::black_box(crate::REVISION);
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) if !e.use_stderr() => {
            let _ = e.print();
            return ExitCode::SUCCESS;
        }
        Err(_) => {
            eprintln!("Invalid option or value. See --help.");
            return 2.into();
        }
    };
    if cli.version || cli.update {
        if std::env::args_os().len() != 2 {
            return 2.into();
        }
        if cli.version {
            println!("{VERSION}");
            return ExitCode::SUCCESS;
        }
        #[cfg(all(any(windows, target_os = "linux"), not(feature = "mock")))]
        return finish(crate::update::run());
        #[cfg(feature = "mock")]
        {
            eprintln!("Use --update alone with a native build.");
            return 2.into();
        }
    }
    #[cfg(windows)]
    let dir = std::env::var_os("APPDATA").map(std::path::PathBuf::from);
    #[cfg(unix)]
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|v| std::path::PathBuf::from(v).join(".config")));
    let Some(dir) = dir else {
        return finish(Err("Cannot locate user config."));
    };
    let path = dir.join("typeport").join(format!("{MODE}.device"));
    let args = match cli.command {
        Some(Command::Revoke) => {
            return finish(match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err("Cannot remove device."),
                _ => {
                    println!("Device revoked.");
                    Ok(())
                }
            });
        }
        Some(Command::Serve(a)) => a,
        None => Serve {
            host: None,
            port: 3847,
            lan: false,
            origin: None,
            qr: false,
            pair: false,
        },
    };
    let (bind, origin) = match args.address() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 2.into();
        }
    };
    finish(
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(listen(args, bind, origin, path)),
    )
}
fn finish(result: Result<()>) -> ExitCode {
    if let Err(e) = result {
        eprintln!("{e}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
#[test]
fn boundaries() {
    for a in [
        "serve --lan --origin https://example.com",
        "--lan",
        "--update=false",
        "serve --mode mock",
        "serve --port 0",
        "revoke --pair",
    ] {
        assert!(
            Cli::try_parse_from(std::iter::once("typeport").chain(a.split_whitespace())).is_err()
        )
    }
    for a in [
        "--host 0.0.0.0",
        "--host 192.168.0.1",
        "--origin https://a/path",
        "--origin https://a@b",
        "--origin http://example.org",
    ] {
        let Some(Command::Serve(s)) = Cli::try_parse_from(
            ["typeport", "serve"]
                .into_iter()
                .chain(a.split_whitespace()),
        )
        .unwrap()
        .command
        else {
            panic!()
        };
        assert!(s.address().is_err())
    }
    let local = Ipv4Addr::new(192, 168, 1, 5);
    let mask = Ipv4Addr::new(255, 255, 255, 0);
    assert!(allowed(local, Ipv4Addr::new(192, 168, 1, 7), mask));
    assert!(!allowed(local, Ipv4Addr::new(192, 168, 2, 5), mask));
    assert!(!allowed(Ipv4Addr::LOCALHOST, local, mask));
}
