#[cfg(not(feature = "host"))]
mod device_app;
#[cfg(feature = "host")]
mod host_app;

fn main() {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--init-root") => {
            let Some(dir) = args.next() else {
                eprintln!("omega-zero: --init-root needs a directory");
                std::process::exit(2);
            };
            omega_zero::root::ensure(std::path::Path::new(&dir));
            return;
        }
        Some("--volume-keys") => {
            let Some(dir) = args.next() else {
                eprintln!("omega-zero: --volume-keys needs the card");
                std::process::exit(2);
            };
            let (mut pid, mut power_off, mut suspends, mut file) = (None, None, None, None);
            while let Some(flag) = args.next() {
                match flag.as_str() {
                    "--menu-quits" => pid = args.next().and_then(|p| p.parse().ok()),
                    "--suspends" => suspends = args.next().and_then(|p| p.parse().ok()),
                    "--power-off" => power_off = args.next().map(std::path::PathBuf::from),
                    "--volume-file" => file = args.next().map(std::path::PathBuf::from),
                    other => eprintln!("omega-zero: --volume-keys: {other}?"),
                }
            }
            let game = pid.map(|pid| omega_zero::volume_keys::Game { pid, power_off });
            let out = match file {
                Some(file) => omega_zero::volume_keys::Output::File(file),
                None => omega_zero::volume_keys::Output::Card,
            };
            omega_zero::volume_keys::run(std::path::Path::new(&dir), game, suspends, out);
            return;
        }
        Some("--download") => {
            let (Some(url), Some(to)) = (args.next(), args.next()) else {
                eprintln!("omega-zero: --download needs a URL and a file");
                std::process::exit(2);
            };
            let whole = omega_zero::https::download(&url, std::path::Path::new(&to));
            std::process::exit(if whole { 0 } else { 1 });
        }
        Some("--progress") => {
            let (Some(dir), Some(title)) = (args.next(), args.next()) else {
                eprintln!("omega-zero: --progress needs the card and a title");
                std::process::exit(2);
            };
            omega_zero::progress::run(std::path::Path::new(&dir), &title);
            return;
        }
        _ => {}
    }

    #[cfg(feature = "host")]
    host_app::run();

    #[cfg(not(feature = "host"))]
    device_app::run();
}
