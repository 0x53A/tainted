use clap::{Parser, Subcommand};
use std::fs;
use std::path::{Path, PathBuf};
use std::io;
use walkdir::WalkDir;

#[derive(Parser)]
#[command(name = "tainted")]
#[command(about = "Backup NixOS mutable state (non-nix-store files)", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// List all mutable files (non-nix-store)
    List {
        /// Directories to ignore
        #[arg(short, long)]
        ignore: Vec<PathBuf>,
    },
    /// Backup mutable files to a directory
    Backup {
        /// Backup destination directory
        target: PathBuf,
        
        /// Directories to ignore
        #[arg(short, long)]
        ignore: Vec<PathBuf>,
    },
}

fn main() -> io::Result<()> {
    let cli = Cli::parse();
    
    // Always blacklist these
    let mut blacklist = vec![
        PathBuf::from("/dev"),
        PathBuf::from("/proc"),
        PathBuf::from("/sys"),
        PathBuf::from("/run"),
        PathBuf::from("/tmp"),
        PathBuf::from("/nix"),
    ];
    
    // Common excludes within allowed directories
    let exclude_patterns = vec![
        "/var/cache",
        "/var/tmp",
        "/var/log/journal",
        "/.cache",
        "/nix/store",
        "/var/lib/systemd/pstore",
        "/var/lib/systemd/coredump",
    ];
    
    match cli.command {
        Commands::List { ignore } => {
            blacklist.extend(ignore);
            list_mutable_files(&blacklist, &exclude_patterns)?;
        }
        Commands::Backup { target, ignore } => {
            blacklist.extend(ignore);
            blacklist.push(target.clone());
            backup_mutable_files(&target, &blacklist, &exclude_patterns)?;
        }
    }
    
    Ok(())
}

fn format_size(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit_idx = 0;
    
    while size >= 1024.0 && unit_idx < UNITS.len() - 1 {
        size /= 1024.0;
        unit_idx += 1;
    }
    
    if unit_idx == 0 {
        format!("{} {}", bytes, UNITS[0])
    } else {
        format!("{:.2} {}", size, UNITS[unit_idx])
    }
}

fn list_mutable_files(blacklist: &[PathBuf], exclude: &[&str]) -> io::Result<()> {
    println!("Listing mutable files...\n");
    
    let mut total_size: u64 = 0;
    
    for entry in WalkDir::new("/")
        .max_depth(1)
        .min_depth(1)
        .follow_links(false)
    {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        
        let path = entry.path();
        
        if blacklist.iter().any(|b| path.starts_with(b)) {
            continue;
        }
        
        if path.is_dir() {
            total_size += scan_directory(path, blacklist, exclude, true)?;
        }
    }
    
    println!("\nTotal size: {}", format_size(total_size));
    Ok(())
}

fn backup_mutable_files(
    backup_target_root: &Path,
    blacklist: &[PathBuf],
    exclude: &[&str]
) -> io::Result<()> {
    println!("Backing up mutable state to: {}\n", backup_target_root.display());
    fs::create_dir_all(backup_target_root)?;
    
    for entry in WalkDir::new("/")
        .max_depth(1)
        .min_depth(1)
        .follow_links(false)
    {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        
        let path = entry.path();
        
        if blacklist.iter().any(|b| path.starts_with(b)) {
            continue;
        }
        
        if path.is_dir() {
            println!("Backing up {}...", path.display());
            scan_directory(path, blacklist, exclude, false)?;
            backup_directory(path, backup_target_root, blacklist, exclude)?;
        }
    }
    
    println!("\nBackup complete!");
    Ok(())
}

fn scan_directory(
    src: &Path,
    blacklist: &[PathBuf],
    exclude: &[&str],
    print: bool,
) -> io::Result<u64> {
    let mut total_size: u64 = 0;
    
    for entry in WalkDir::new(src).follow_links(false) {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                if print {
                    eprintln!("Warning: {}", e);
                }
                continue;
            }
        };
        
        let path = entry.path();
        let path_str = path.to_string_lossy();
        
        // Check blacklist
        if blacklist.iter().any(|b| path.starts_with(b)) {
            continue;
        }
        
        // Check exclusions
        if exclude.iter().any(|ex| path_str.contains(ex)) {
            continue;
        }
        
        // Skip nix store symlinks
        if path.is_symlink() {
            if let Ok(target) = fs::read_link(path) {
                if target.to_string_lossy().contains("/nix/store") {
                    continue;
                }
            }
        }
        
        if print && (path.is_file() || (path.is_symlink() && !path.is_dir())) {
            if let Ok(metadata) = entry.metadata() {
                let size = metadata.len();
                total_size += size;
                println!("{:>12}  {}", format_size(size), path.display());
            }
        }
    }
    Ok(total_size)
}

fn backup_directory(
    src: &Path,
    backup_target_root: &Path,
    blacklist: &[PathBuf],
    exclude: &[&str],
) -> io::Result<()> {
    for entry in WalkDir::new(src).follow_links(false) {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                eprintln!("Warning: {}", e);
                continue;
            }
        };
        
        let path = entry.path();
        let path_str = path.to_string_lossy();
        
        // Check blacklist
        if blacklist.iter().any(|b| path.starts_with(b)) {
            continue;
        }
        
        // Check exclusions
        if exclude.iter().any(|ex| path_str.contains(ex)) {
            continue;
        }
        
        // Skip nix store symlinks
        if path.is_symlink() {
            if let Ok(target) = fs::read_link(path) {
                if target.to_string_lossy().contains("/nix/store") {
                    continue;
                }
            }
        }
        
        let dest = backup_target_root.join(path.strip_prefix("/").unwrap());
        
        if path.is_dir() {
            fs::create_dir_all(&dest).ok();
        } else if path.is_file() {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            if let Err(e) = fs::copy(path, &dest) {
                eprintln!("Warning: Failed to copy {}: {}", path_str, e);
            }
        } else if path.is_symlink() {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            if let Ok(target) = fs::read_link(path) {
                #[cfg(unix)]
                std::os::unix::fs::symlink(&target, &dest).ok();
            }
        }
    }
    Ok(())
}