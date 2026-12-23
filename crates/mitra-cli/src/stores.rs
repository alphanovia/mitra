//! The stores of a run (ouivibe's 40): several files of evidence read as
//! one, so that what one says holds of the others too (a tie in one, the
//! review that sees it in another), each finding placed in its own file.

use mitra_lang::parse::ParseError;
use mitra_lang::store::ReaderFinding;

/// The store files, in the order given, and all of them as one text.
pub struct Stores {
    files: Vec<(String, String)>,
    name: String,
    text: String,
}

impl Stores {
    /// `files`: each one's name, as a finding writes it, and its text.
    pub fn of(files: Vec<(String, String)>) -> Stores {
        let name = files.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ");
        // One line starts where the file before it ends: a file with no
        // last newline does not run into the next one.
        let text = files.iter().map(|(_, t)| if t.ends_with('\n') || files.len() == 1 { t.clone() } else { format!("{t}\n") }).collect();
        Stores { files, name, text }
    }

    /// As one store, its name and its text; none with no file.
    pub fn read(&self) -> Option<(&str, &str)> {
        (!self.files.is_empty()).then_some((self.name.as_str(), self.text.as_str()))
    }

    /// The file line `line` of the whole is in, and which of its lines.
    fn place(&self, line: usize) -> Option<(&(String, String), usize)> {
        let mut before = 0;
        for file in &self.files {
            let lines = file.1.lines().count();
            if line <= before + lines {
                return Some((file, line - before));
            }
            before += lines;
        }
        // Past the end: the last file's.
        self.files.last().map(|f| (f, line + f.1.lines().count() - before))
    }

    /// A finding of the whole, placed in its own file.
    pub fn placed(&self, finding: &mut ReaderFinding) {
        if self.files.len() > 1 && finding.file == self.name {
            if let Some(((name, _), line)) = self.place(finding.line) {
                (finding.file, finding.line) = (name.clone(), line);
            }
        }
    }

    /// An error of reading the whole, shown in its own file.
    pub fn error(&self, e: &ParseError) -> String {
        match self.place(e.at.line) {
            Some(((name, text), line)) => {
                let mut e = e.clone();
                e.at.line = line;
                e.render(name, text)
            }
            None => e.render("store", ""),
        }
    }
}
