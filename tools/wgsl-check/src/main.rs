use std::{env, fs, path::PathBuf, process::ExitCode};

fn checked(source: &str) -> Result<(), String> {
    let module = naga::front::wgsl::parse_str(source).map_err(|error| error.emit_to_string(source))?;
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .map(|_| ())
        .map_err(|error| error.emit_to_string(source))
}

fn main() -> ExitCode {
    let Some(folder) = env::args().nth(1) else {
        eprintln!("usage: wgsl-check <folder of .wgsl files>");
        return ExitCode::from(2);
    };
    let mut files: Vec<PathBuf> = match fs::read_dir(&folder) {
        Ok(entries) => entries.flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|end| end == "wgsl")).collect(),
        Err(error) => {
            eprintln!("{folder}: {error}");
            return ExitCode::from(2);
        }
    };
    files.sort();
    let mut wrong = 0;
    for path in &files {
        let source = fs::read_to_string(path).unwrap_or_default();
        if let Err(error) = checked(&source) {
            wrong += 1;
            println!("WRONG {}\n{error}", path.display());
        }
    }
    println!("CHECKED {} WRONG {wrong}", files.len());
    if wrong == 0 && !files.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
