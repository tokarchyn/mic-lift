use crate::hear::{MAX_SECONDS, RATE, WINDOW_SECONDS};
use objc2_foundation::{NSBundle, NSFileManager, NSSearchPathDirectory, NSSearchPathDomainMask};
use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

const FOLDER: &str = "Recordings";
const HEADER: usize = 44;
const FLOAT: u16 = 3;
const SAMPLE: usize = size_of::<f32>();

pub fn read(source: &str) -> Option<Vec<f32>> {
    decode(&fs::read(file(&home()?, source)).ok()?)
}

pub fn keep(source: &str, clip: &[f32]) {
    if let Some(home) = home() {
        let _ = write(&home, source, clip);
    }
}

pub fn forget() {
    if let Some(home) = home() {
        remove(&home);
    }
}

fn home() -> Option<PathBuf> {
    NSBundle::mainBundle().bundleIdentifier()?;
    let support = NSFileManager::defaultManager().URLsForDirectory_inDomains(
        NSSearchPathDirectory::ApplicationSupportDirectory,
        NSSearchPathDomainMask::UserDomainMask,
    );
    let support = support.firstObject()?.path()?.to_string();
    Some(Path::new(&support).join(crate::name()))
}

fn file(home: &Path, source: &str) -> PathBuf {
    let name: String = source
        .bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b' ' | b'-' | b'_' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect();
    home.join(FOLDER).join(format!("{name}.wav"))
}

fn write(home: &Path, source: &str, clip: &[f32]) -> io::Result<()> {
    let file = file(home, source);
    let draft = file.with_extension("part");
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(home.join(FOLDER))?;
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&draft)?
        .write_all(&encode(clip))?;
    fs::rename(draft, file)
}

fn remove(home: &Path) {
    let _ = fs::remove_dir_all(home.join(FOLDER));
    let _ = fs::remove_dir(home);
}

fn header(length: usize) -> Vec<u8> {
    let rate = RATE as u32;
    let mut header = Vec::with_capacity(HEADER);
    header.extend(b"RIFF");
    header.extend((length as u32 + HEADER as u32 - 8).to_le_bytes());
    header.extend(b"WAVEfmt ");
    header.extend(16u32.to_le_bytes());
    header.extend(FLOAT.to_le_bytes());
    header.extend(1u16.to_le_bytes());
    header.extend(rate.to_le_bytes());
    header.extend((rate * SAMPLE as u32).to_le_bytes());
    header.extend((SAMPLE as u16).to_le_bytes());
    header.extend((SAMPLE as u16 * 8).to_le_bytes());
    header.extend(b"data");
    header.extend((length as u32).to_le_bytes());
    header
}

fn encode(clip: &[f32]) -> Vec<u8> {
    let mut bytes = header(clip.len() * SAMPLE);
    bytes.extend(clip.iter().flat_map(|sample| sample.to_le_bytes()));
    bytes
}

fn decode(bytes: &[u8]) -> Option<Vec<f32>> {
    let (head, data) = bytes.split_at_checked(HEADER)?;
    let (samples, rest) = data.as_chunks::<SAMPLE>();
    let clip: Vec<f32> = samples.iter().copied().map(f32::from_le_bytes).collect();
    let seconds = clip.len() as f64 / RATE;
    let whole = head == header(data.len()) && rest.is_empty();
    let usable = (WINDOW_SECONDS..=MAX_SECONDS).contains(&seconds)
        && clip.iter().all(|sample| sample.is_finite());
    (whole && usable).then_some(clip)
}

#[cfg(test)]
mod tests;
