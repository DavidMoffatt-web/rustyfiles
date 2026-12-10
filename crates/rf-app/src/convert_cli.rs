//! `rustyfiles convert <files...> --to <format> [--quality 1-100] [--max <px>]`: the converter from a terminal or a script (step 1d of
//! the converter's plan). The same work as the right-click menu's Convert (`rf_win::convert::pictures`): the new files go next to the
//! originals and never replace a file. No window, no settings: it prints one line a file ("source -> new" or "source: why") where the
//! caller reads (`state_api::write_out`), and exits 0 when every file was converted, 1 when some were not, 2 for a command it cannot
//! read (with the usage).

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use rf_convert::{DocFormat, PictureFormat, PictureOptions, TextFormat};

pub const ARG: &str = "convert";

/// What the files are to become: a picture format, a text one (plain text, Markdown, HTML), or a document of the document family
/// (`--to pdf` or `--to docx`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Picture(PictureFormat),
    Text(TextFormat),
    Document(DocFormat),
}

/// What the command line asks for.
#[derive(Debug, PartialEq)]
pub struct Job {
    pub files: Vec<PathBuf>,
    pub format: Target,
    pub quality: u8,
    pub max_side: Option<u32>,
    /// Pictures into a PDF: a PDF each, not one with a page a picture.
    pub separate: bool,
    /// The resolution PDF pages are drawn at, when a PDF turns into pictures.
    pub dpi: u32,
}

const USAGE: &str = "usage: rustyfiles convert <files...> --to <png|jpg|webp|jxl|bmp|tif|gif|ico|qoi|md|html|txt|pdf|docx> [--quality 1-100] [--max <pixels>] [--separate] [--dpi <n>]";

/// Reads the words after `convert`. A format is named by its extension (`png`, `jpg`, `jpeg`, `tiff`, `jxl`…), in any case.
pub fn parse(args: &[String]) -> Result<Job, String> {
    let mut files = Vec::new();
    let (mut format, mut quality, mut max_side) = (None, 90u8, None);
    let (mut separate, mut dpi) = (false, 150u32);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().cloned().ok_or_else(|| format!("{name} needs a value"));
        match a.as_str() {
            "--to" => {
                let v = value("--to")?;
                let ext = v.trim_start_matches('.').to_ascii_lowercase();
                let target = PictureFormat::of_ext(&ext)
                    .map(Target::Picture)
                    .or_else(|| TextFormat::of_ext(&ext).map(Target::Text))
                    .or_else(|| (ext == "pdf").then_some(Target::Document(DocFormat::Pdf)))
                    .or_else(|| (ext == "docx").then_some(Target::Document(DocFormat::Docx)));
                format = Some(target.ok_or_else(|| format!("unknown format: {v}"))?);
            }
            "--quality" => {
                let v = value("--quality")?;
                quality = v.parse::<u8>().ok().filter(|q| (1..=100).contains(q)).ok_or_else(|| format!("--quality takes 1 to 100, not {v}"))?;
            }
            "--max" => {
                let v = value("--max")?;
                max_side = Some(v.parse::<u32>().ok().filter(|m| *m >= 1).ok_or_else(|| format!("--max takes a number of pixels, not {v}"))?);
            }
            "--separate" => separate = true,
            "--dpi" => {
                let v = value("--dpi")?;
                dpi = v.parse::<u32>().ok().filter(|d| (36..=1200).contains(d)).ok_or_else(|| format!("--dpi takes 36 to 1200, not {v}"))?;
            }
            s if s.starts_with("--") => return Err(format!("unknown option: {s}")),
            s => files.push(PathBuf::from(s)),
        }
    }
    let format = format.ok_or("--to is missing")?;
    if files.is_empty() {
        return Err("no files given".into());
    }
    Ok(Job { files, format, quality, max_side, separate, dpi })
}

/// Runs `rustyfiles convert …` (the words after `convert`). The exit code.
pub fn run(args: &[String]) -> i32 {
    let job = match parse(args) {
        Ok(job) => job,
        Err(why) => {
            crate::state_api::write_out(&format!("{why}\n{USAGE}"));
            return 2;
        }
    };
    // relative names are the terminal's folder's
    let here = std::env::current_dir().unwrap_or_default();
    let files: Vec<PathBuf> = job.files.iter().map(|f| if f.is_absolute() { f.clone() } else { here.join(f) }).collect();
    let lines = convert_all(&job, &files);
    let failed = lines.iter().filter(|(ok, _)| !ok).count();
    for (_, line) in &lines {
        crate::state_api::write_out(line);
    }
    i32::from(failed > 0)
}

/// One line the command prints for a file: "source -> new" (with what could not be kept in brackets), or "source: why".
fn done_line(source: &Path, new: &[PathBuf], notes: &[String]) -> (bool, String) {
    let made = new.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ");
    let said = if notes.is_empty() { String::new() } else { format!(" [{}]", notes.join("; ")) };
    (true, format!("{} -> {made}{said}", source.display()))
}

fn failed_line(source: &Path, why: &anyhow::Error) -> (bool, String) {
    (false, format!("{}: {why:#}", source.display()))
}

/// The lines (ok or not) of the whole job: every file is said, in the order given (pictures and PDFs gathered by kind).
fn convert_all(job: &Job, files: &[PathBuf]) -> Vec<(bool, String)> {
    let never = AtomicBool::new(false);
    let options = PictureOptions { quality: job.quality, max_side: job.max_side, ..PictureOptions::default() };
    let mut lines = Vec::new();
    // a document of the family, each beside itself
    let document = |f: &PathBuf, to: DocFormat, lines: &mut Vec<(bool, String)>| match rf_convert::convert_document_file(f, to) {
        Ok(done) => lines.push(done_line(f, &done.files, &done.notes)),
        Err(e) => lines.push(failed_line(f, &e)),
    };
    match job.format {
        Target::Picture(format) => {
            // (a PDF is drawn page by page; a file that is neither is said as such, not as a picture that could not be read)
            let ext = |f: &PathBuf| rf_convert::ext_of(f);
            let pdfs: Vec<PathBuf> = files.iter().filter(|f| ext(f) == "pdf").cloned().collect();
            let pictures: Vec<PathBuf> = files.iter().filter(|f| rf_convert::is_picture(&ext(f))).cloned().collect();
            for f in files.iter().filter(|f| ext(f) != "pdf" && !rf_convert::is_picture(&ext(f))) {
                lines.push(failed_line(f, &anyhow::anyhow!("not a picture the converter takes")));
            }
            for o in rf_win::convert_documents::pdf_pages(&pdfs, format, &options, job.dpi, &never, &|_, _, _| {}) {
                match &o.result {
                    Ok(made) => lines.push(done_line(&o.source, made, &[])),
                    Err(e) => lines.push(failed_line(&o.source, e)),
                }
            }
            for o in rf_win::convert::pictures(&pictures, format, &options, &never, &|_, _, _| {}) {
                match &o.result {
                    Ok(new) => lines.push(done_line(&o.source, std::slice::from_ref(new), &[])),
                    Err(e) => lines.push(failed_line(&o.source, e)),
                }
            }
        }
        Target::Text(format) => {
            let to = match format {
                TextFormat::Txt => DocFormat::Txt,
                TextFormat::Md => DocFormat::Md,
                TextFormat::Html => DocFormat::Html,
            };
            // (text files are quick: one after another; a DOCX, EPUB or ODT goes through the document family)
            for f in files {
                if rf_convert::is_document_source(&rf_convert::ext_of(f)) {
                    document(f, to, &mut lines);
                } else {
                    match rf_convert::convert_text_file(f, format) {
                        Ok(new) => lines.push(done_line(f, &[new], &[])),
                        Err(e) => lines.push(failed_line(f, &e)),
                    }
                }
            }
        }
        Target::Document(to) => {
            let pictures: Vec<PathBuf> = if to == DocFormat::Pdf { files.iter().filter(|f| rf_convert::is_picture(&rf_convert::ext_of(f))).cloned().collect() } else { Vec::new() };
            for f in files.iter().filter(|f| !pictures.contains(f)) {
                document(f, to, &mut lines);
            }
            // pictures into a PDF: one with a page a picture, or a PDF each
            if !pictures.is_empty() {
                if job.separate {
                    for o in rf_win::convert_documents::pictures_to_pdfs(&pictures, &options, &never, &|_, _, _| {}) {
                        match &o.result {
                            Ok(new) => lines.push(done_line(&o.source, std::slice::from_ref(new), &[])),
                            Err(e) => lines.push(failed_line(&o.source, e)),
                        }
                    }
                } else {
                    match rf_win::convert_documents::pictures_to_pdf(&pictures, &options, &never, &|_, _, _| {}) {
                        Ok(Some(made)) => {
                            let mut sorted = pictures.clone();
                            sorted.sort_by(|a, b| rf_convert::natural_cmp(&a.file_name().unwrap_or_default().to_string_lossy(), &b.file_name().unwrap_or_default().to_string_lossy()));
                            for (src, why) in &made.skipped {
                                lines.push((false, format!("{}: {why}", src.display())));
                            }
                            let used: Vec<String> = sorted.iter().filter(|p| !made.skipped.iter().any(|(s, _)| s == *p)).map(|p| p.display().to_string()).collect();
                            lines.push((true, format!("{} -> {} ({} pages)", used.join(", "), made.path.display(), made.pages)));
                        }
                        Ok(None) => {}
                        Err(e) => lines.push((false, format!("{}: {e:#}", pictures[0].display()))),
                    }
                }
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::{Job, Target, parse};
    use rf_convert::{DocFormat, PictureFormat, TextFormat};
    use std::path::{Path, PathBuf};

    fn words(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn a_command_line_is_read_and_a_wrong_one_is_said() {
        assert_eq!(
            parse(&words("a.png b.heic --to JPG --quality 80 --max 1920")),
            Ok(Job { files: vec![PathBuf::from("a.png"), PathBuf::from("b.heic")], format: Target::Picture(PictureFormat::Jpeg), quality: 80, max_side: Some(1920), separate: false, dpi: 150 })
        );
        assert_eq!(parse(&words("x.png --to .webp")).map(|j| (j.format, j.quality, j.max_side)), Ok((Target::Picture(PictureFormat::Webp), 90, None)));
        assert_eq!(parse(&words("notes.md --to HTML")).map(|j| j.format), Ok(Target::Text(TextFormat::Html)));
        assert!(parse(&words("x.png")).is_err(), "no format");
        assert!(parse(&words("--to png")).is_err(), "no files");
        assert_eq!(parse(&words("a.md b.html --to PDF")).map(|j| j.format), Ok(Target::Document(DocFormat::Pdf)));
        assert_eq!(parse(&words("a.md --to docx")).map(|j| j.format), Ok(Target::Document(DocFormat::Docx)));
        assert_eq!(parse(&words("a.png b.png --to pdf --separate --dpi 200")).map(|j| (j.separate, j.dpi)), Ok((true, 200)));
        assert!(parse(&words("a.pdf --to png --dpi 5")).is_err());
        assert!(parse(&words("x.png --to odt")).is_err());
        assert!(parse(&words("x.png --to png --quality 0")).is_err());
        assert!(parse(&words("x.png --to png --quality")).is_err(), "a value missing at the end");
        assert!(parse(&words("x.png --to png --fast")).is_err());
    }
}
