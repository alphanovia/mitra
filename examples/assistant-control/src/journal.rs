//! Append-only journal of records, one line each, synced before the caller
//! acknowledges anything. Memory-only when no path is given (tests).

use crate::wire::Rec;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

pub struct Journal {
    file: Option<File>,
    path: Option<PathBuf>,
}

impl Journal {
    pub fn memory() -> Journal {
        Journal { file: None, path: None }
    }

    /// Opens (creating) the file and returns the records already in it.
    /// A torn last line (crash mid-write) is dropped and truncated away.
    pub fn open(path: &Path, max_fields: usize) -> io::Result<(Journal, Vec<Rec>)> {
        let mut recs = Vec::new();
        let mut good_len: u64 = 0;
        if path.exists() {
            let f = File::open(path)?;
            let mut r = BufReader::new(f);
            let mut line = String::new();
            loop {
                line.clear();
                let n = r.read_line(&mut line)?;
                if n == 0 {
                    break;
                }
                if !line.ends_with('\n') {
                    break; // torn write
                }
                match Rec::parse(&line, max_fields) {
                    Ok(rec) => recs.push(rec),
                    Err(e) => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!("{}: corrupt record after {} good ones: {}", path.display(), recs.len(), e),
                        ))
                    }
                }
                good_len += n as u64;
            }
        }
        let file = OpenOptions::new().create(true).append(true).read(true).open(path)?;
        if file.metadata()?.len() != good_len {
            file.set_len(good_len)?;
        }
        Ok((Journal { file: Some(file), path: Some(path.to_path_buf()) }, recs))
    }

    pub fn append(&mut self, rec: &Rec) -> io::Result<()> {
        if let Some(f) = &mut self.file {
            let mut line = rec.to_line();
            line.push('\n');
            f.write_all(line.as_bytes())?;
            f.sync_data()?;
        }
        Ok(())
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}
