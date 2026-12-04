#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_os = "macos"))]
fn main() {
    #[cfg(feature = "desktop-debug")]
    fm27_desktop::run();
    #[cfg(not(feature = "desktop-debug"))]
    {
        eprintln!("Oyun içi Asistan şu anda macOS ARM64 gerektiriyor.");
        std::process::exit(1);
    }
}

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 1 {
        if args[0] == "--help" || args[0] == "-h" {
            println!("FM27 Assistant\nArgümansız açılış: görünmez hizmetle FM27’yi başlatır.\n--version: sürümü gösterir.\n--desktop: yalnız desktop-debug geliştirme derlemesinde bulunur.");
            return std::process::ExitCode::SUCCESS;
        }
        if args[0] == "--version" || args[0] == "-V" {
            println!("FM27 Assistant {}", env!("CARGO_PKG_VERSION"));
            return std::process::ExitCode::SUCCESS;
        }
        if args[0] == "--desktop" {
            #[cfg(feature = "desktop-debug")]
            {
                fm27_desktop::run();
                return std::process::ExitCode::SUCCESS;
            }
            #[cfg(not(feature = "desktop-debug"))]
            {
                eprintln!("Bu üretim derlemesinde ayrı masaüstü arayüzü bulunmuyor.");
                return std::process::ExitCode::FAILURE;
            }
        }
    }
    if !args.is_empty() {
        eprintln!("Başlatma seçeneği tanınmadı. Yardım için --help kullan.");
        return std::process::ExitCode::FAILURE;
    }
    match fm27_desktop::launcher::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
