use super::*;
use std::os::unix::fs::PermissionsExt;

const SHURE: &str = "AppleUSBAudioEngine:Shure Inc:Shure MVX2U:MVX2U#3-6a90:2,3";

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let home = std::env::temp_dir().join(format!("miclift-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        Self(home)
    }

    fn read(&self, source: &str) -> Option<Vec<f32>> {
        decode(&fs::read(file(&self.0, source)).ok()?)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn clip(level: f32) -> Vec<f32> {
    (0..RATE as usize)
        .map(|i| level * (i as f32 * 0.05).sin())
        .collect()
}

#[test]
fn each_microphone_gets_its_own_recording_back_exactly_as_it_was() {
    let home = Home::new("each");
    assert_eq!(home.read(SHURE), None);
    write(&home.0, SHURE, &clip(0.3)).unwrap();
    write(&home.0, "BuiltInMicrophoneDevice", &clip(0.00001)).unwrap();
    assert_eq!(home.read(SHURE), Some(clip(0.3)));
    assert_eq!(home.read("BuiltInMicrophoneDevice"), Some(clip(0.00001)));
    assert_eq!(home.read("Another"), None);
}

#[test]
fn a_new_recording_replaces_the_old_one_and_leaves_nothing_else() {
    let home = Home::new("replaces");
    write(&home.0, SHURE, &clip(0.3)).unwrap();
    write(&home.0, SHURE, &clip(0.1)).unwrap();
    assert_eq!(home.read(SHURE), Some(clip(0.1)));
    let files = fs::read_dir(home.0.join(FOLDER)).unwrap().count();
    assert_eq!(files, 1);
}

#[test]
fn only_the_owner_can_read_a_recording() {
    let home = Home::new("owner");
    write(&home.0, SHURE, &clip(0.3)).unwrap();
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&file(&home.0, SHURE)), 0o600);
    assert_eq!(mode(&home.0.join(FOLDER)), 0o700);
}

#[test]
fn microphone_names_cant_leave_the_folder_or_share_a_file() {
    let home = Path::new("/home");
    let folder = home.join(FOLDER);
    let sources = ["../../x", "a/b", "a:b", "a%2Fb", "a.b", "..", "", "Mikrofón"];
    let files = sources.map(|source| file(home, source));
    for (i, file) in files.iter().enumerate() {
        assert_eq!(file.parent(), Some(&*folder));
        assert!(!files[..i].contains(file));
    }
}

#[test]
fn damaged_files_count_as_no_recording() {
    let good = encode(&clip(0.3));
    assert!(decode(&good).is_some());
    for size in [0, 10, HEADER, HEADER + 1, good.len() - 4, good.len() - 1] {
        assert_eq!(decode(&good[..size]), None, "{size}");
    }
    let mut longer = good.clone();
    longer.extend([0; 4]);
    assert_eq!(decode(&longer), None);
    let mut stereo = good.clone();
    stereo[22] = 2;
    assert_eq!(decode(&stereo), None);
    for bad in [f32::NAN, f32::INFINITY] {
        let mut clip = clip(0.3);
        clip[100] = bad;
        assert_eq!(decode(&encode(&clip)), None);
    }
    assert_eq!(decode(&encode(&[])), None);
    assert_eq!(decode(&encode(&[0.1; 100])), None);
    assert!(decode(&encode(&vec![0.1; 48000 * 15])).is_some());
    assert_eq!(decode(&encode(&vec![0.1; 48000 * 15 + 1])), None);
}

#[test]
fn forgetting_removes_the_recordings_but_no_other_files() {
    let home = Home::new("forgetting");
    write(&home.0, SHURE, &clip(0.3)).unwrap();
    remove(&home.0);
    assert!(!home.0.exists());
    write(&home.0, SHURE, &clip(0.3)).unwrap();
    fs::write(home.0.join("note"), "keep").unwrap();
    remove(&home.0);
    assert!(home.0.join("note").exists() && !home.0.join(FOLDER).exists());
}

#[test]
fn builds_outside_an_app_never_touch_the_disk() {
    assert_eq!(home(), None);
}
