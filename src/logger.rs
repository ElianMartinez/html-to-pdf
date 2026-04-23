//! logger.rs
//! Configuración del logger usando env_logger.

use std::fs::{File, OpenOptions};
use std::path::Path;

use env_logger::{Builder, Target};

pub fn init_logger() {
    // Intentar escribir a archivo local, si falla usar stdout
    let log_file = try_create_log_file();

    let mut builder = Builder::from_env(env_logger::Env::default().default_filter_or("debug"));
    builder.format_timestamp_secs();
    builder.write_style(env_logger::WriteStyle::Never);

    if let Some(file) = log_file {
        builder.target(Target::Pipe(Box::new(file)));
    } else {
        builder.target(Target::Stdout);
    }

    builder.init();
}

fn try_create_log_file() -> Option<File> {
    // Intentar varias ubicaciones en orden de preferencia
    let paths = [
        "logs/pdf_service.log",
        "./pdf_service.log",
        "/var/log/pdf_service.log",
    ];

    for path_str in paths {
        let path = Path::new(path_str);

        // Crear directorio padre si no existe
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        if let Ok(file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            return Some(file);
        }
    }

    None // Si todo falla, usar stdout
}
