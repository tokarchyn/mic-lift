import os
import shutil
import subprocess
import sys
import wave
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

REPO = Path(__file__).resolve().parents[4]
USAGE = "usage: render.py <scratch folder> <output folder>"
VOICE = "Samantha"
LINES = {
    "normal": "Hi everyone, thanks for joining. Can you all hear me okay?",
    "quiet": "I will share the notes after the call.",
    "loud": "Great, let's get started!",
}

MAIN = r'''
fn main() {
    autoreleasepool(|_| {
        let mtm = MainThreadMarker::new().unwrap();
        appear_active();
        let ns = NSApplication::sharedApplication(mtm);
        ns.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        let this = App::alloc(mtm).set_ivars(State::default());
        let app: Retained<App> = unsafe { msg_send![super(this), init] };
        let panel = app.ivars().panel.get_or_init(|| Panel::new(&app, None));
        panel.hear.demo();
        panel.demo_home();
        panel.snapshot("window");
        panel.toggle_configuration();
        panel.snapshot("tune");
        panel.hear.demo_profiles();
    });
}

extern "C-unwind" fn yes(_: *mut AnyObject, _: Sel) -> Bool {
    Bool::YES
}

fn appear_active() {
    let imp: objc2::runtime::Imp =
        unsafe { std::mem::transmute(yes as extern "C-unwind" fn(*mut AnyObject, Sel) -> Bool) };
    for (class, names) in [
        (c"NSWindow", &[
            "isKeyWindow", "isMainWindow", "_hasActiveAppearance", "_hasKeyAppearance", "_hasMainAppearance",
            "_hasActiveAppearanceIgnoringKeyFocus", "_hasActiveControls", "hasKeyAppearance", "hasMainAppearance",
            "_isKeyWindow", "_isKeyWindowIgnoringFocus", "_forceMainAppearance", "isOnActiveSpace",
            "_isOnActiveScreen", "_hostWindowIsKey",
        ][..]),
        (c"NSApplication", &["isActive", "_isActive", "_isActiveApp"][..]),
    ] {
        let class = objc2::runtime::AnyClass::get(class).unwrap();
        for name in names {
            let sel = Sel::register(&std::ffi::CString::new(*name).unwrap());
            unsafe {
                objc2::ffi::class_replaceMethod(class as *const _ as *mut _, sel, imp, c"c@:".as_ptr());
            }
        }
    }
}
'''

PANEL = r'''impl Panel {
    pub fn demo_home(&self) {
        let fill = |popup: &NSPopUpButton, titles: &[&str]| {
            popup.removeAllItems();
            for title in titles {
                popup.addItemWithTitle(&NSString::from_str(title));
            }
            popup.selectItemAtIndex(0);
            popup.setEnabled(true);
        };
        fill(&self.source, &["Wireless GO RX", "MacBook Pro Microphone"]);
        fill(&self.microphone, &["Mic Lift Enhanced", "Wireless GO RX", "MacBook Pro Microphone"]);
        fill(&self.ignored, &["None", "Wireless GO RX", "MacBook Pro Microphone"]);
        self.show_shortcut("⌥⌘M");
        self.show_mute(false, None);
        self.set_status(&NSString::from_str("Live · 48 kHz"), true, true, false);
        let mut seed = 7u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed as f32 / 4294967296.
        };
        let boost = 13.8;
        for i in 0..400 {
            let t = i as f32;
            let word = (t * 0.55).sin().abs() * (t * 0.13).sin().abs();
            let phrase = ((t / 46.).fract() < 0.78) as u8 as f32;
            let speech = word * phrase;
            let output = if speech > 0.08 { -34. + 24. * speech + 3. * noise() } else { -66. + 6. * noise() };
            if i == 399 {
                self.readouts.replace(ReadoutClock::default());
            }
            self.update(Levels { input: output - boost, output, reduction: 0., rms: -33.4, boost });
        }
    }

    pub fn snapshot(&self, name: &str) {
        let view = unsafe { self.window.contentView().unwrap().superview().unwrap() };
        snapshot_view(&view, name);
    }
}

pub fn snapshot_view(view: &NSView, name: &str) {
        view.layoutSubtreeIfNeeded();
        let bounds = view.bounds();
        unsafe {
            let class = objc2::runtime::AnyClass::get(c"NSBitmapImageRep").unwrap();
            let rep: objc2::rc::Allocated<objc2::runtime::AnyObject> = objc2::msg_send![class, alloc];
            let rep: Retained<objc2::runtime::AnyObject> = objc2::msg_send![rep,
                initWithBitmapDataPlanes: std::ptr::null_mut::<*mut u8>(),
                pixelsWide: (bounds.size.width * 2.) as isize,
                pixelsHigh: (bounds.size.height * 2.) as isize,
                bitsPerSample: 8isize,
                samplesPerPixel: 4isize,
                hasAlpha: true,
                isPlanar: false,
                colorSpaceName: &*NSString::from_str("NSCalibratedRGBColorSpace"),
                bytesPerRow: 0isize,
                bitsPerPixel: 0isize];
            let _: () = objc2::msg_send![&*rep, setSize: bounds.size];
            let _: () = objc2::msg_send![view, cacheDisplayInRect: bounds, toBitmapImageRep: &*rep];
            let data: Retained<objc2_foundation::NSData> = objc2::msg_send![&*rep, TIFFRepresentation];
            let folder = std::env::var("RENDER_OUT").unwrap();
            std::fs::write(format!("{folder}/{name}.tiff"), data.to_vec()).unwrap();
        }
}

#[cfg(test)]
mod tests {'''

HEAR = r'''impl Hear {
    pub fn demo(&self) {
        let voices = std::env::var("RENDER_VOICE").unwrap();
        let mut seed = 342u32;
        let mut room = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed as f32 / 4294967296. - 0.5) * 0.002
        };
        let mut clip: Vec<f32> = (0..40000).map(|_| room()).collect();
        for (name, level) in [("normal", 0.022), ("quiet", 0.0035), ("loud", 0.19)] {
            let voice: Vec<f32> = std::fs::read(format!("{voices}/{name}.raw")).unwrap()
                .chunks_exact(2)
                .map(|p| i16::from_le_bytes([p[0], p[1]]) as f32 / 32768.)
                .collect();
            let rms = (voice.iter().map(|x| x * x).sum::<f32>() / voice.len() as f32).sqrt();
            clip.extend(voice.iter().map(|x| x * level / rms + room()));
            clip.extend((0..44000).map(|_| room()));
        }
        self.load(None, Profile::default(), Library::default());
        self.act(|s| {
            s.live = true;
            s.take = Some(Take::new(&clip, s.profile));
            s.clip = Arc::new(clip);
            s.takes += 1;
            let outcome = auto::tune(&s.clip, s.profile.settings());
            s.use_tuning(outcome, None);
            s.library.save("Desk", s.profile, s.profile, dates::now());
            s.tuned_at = None;
        });
    }

    pub fn demo_profiles(&self) {
        use crate::library::{Base, Earlier, Kind, Named, Row, Story};
        const MINUTE: i64 = 60;
        const HOUR: i64 = 60 * MINUTE;
        const DAY: i64 = 24 * HOUR;
        let now = dates::now();
        let desk = self.state.borrow().profile;
        let couch = Profile { boost_tenths: 260, floor: -52, goal: -16, low_cut: true, ..desk };
        let fixed = Profile { boost_tenths: 96, ..Profile::default().with_mode(false) };
        let earlier = |profile, ago: i64, used: i64, tuned: bool, story| Earlier {
            profile,
            left: now - ago,
            used: used as u64,
            tuned: tuned.then_some(now - ago - used),
            story,
        };
        self.act(|s| {
            s.library.microphone = "Wireless GO RX".into();
            s.library.named.push(Named { id: 9, name: "Couch".into(), profile: couch });
            s.library.earlier = vec![
                earlier(Profile { floor: -62, ..desk }, 97 * MINUTE, 3 * HOUR, false, Story::From("Desk".into())),
                earlier(fixed, 27 * HOUR + 12 * MINUTE, 40 * MINUTE, false, Story::Used),
                earlier(Profile { boost_tenths: 280, floor: -57, goal: -16, ..desk }, 5 * DAY + 6 * HOUR - 21 * MINUTE, 3 * DAY, true, Story::Used),
            ];
        });
        let row = Row {
            kind: Kind::Now,
            title: "Desk".into(),
            detail: String::new(),
            profile: desk,
            base: Base::Settings(desk),
            suggestion: String::new(),
        };
        let s = self.state.borrow();
        self.list.prepare(vec![Shelf { microphone: "Shure MVX2U".into(), rows: vec![row] }], &s);
        self.list.render(&s);
        self.list.snapshot("profiles");
    }
}

#[cfg(test)]
mod tests;'''

LIST = r'''
impl List {
    pub fn snapshot(&self, name: &str) {
        let bounds = NSRect::new(NSPoint::new(0., 0.), self.page.frame().size);
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(self.app.mtm()),
                bounds,
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        window.setAppearance(NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref());
        let back = Board::new(self.app.mtm(), bounds);
        back.surface(bounds, &ink(0x2c2c30), 0.);
        window.setContentView(Some(&back));
        back.addSubview(&self.page);
        crate::panel::snapshot_view(&back, name);
        std::mem::forget(window);
    }
}
'''


def speak(folder):
    folder.mkdir(parents=True, exist_ok=True)
    for name, line in LINES.items():
        spoken = folder / f"{name}.wav"
        subprocess.run(["say", "-v", VOICE, "-o", str(spoken), "--data-format=LEI16@48000", line], check=True)
        with wave.open(str(spoken)) as recording:
            (folder / f"{name}.raw").write_bytes(recording.readframes(recording.getnframes()))


def replace_once(path, old, new):
    text = path.read_text()
    if text.count(old) != 1:
        sys.exit(f"render: {path.name} changed, so the harness no longer fits. Update render.py where it patches {path.name}.")
    path.write_text(text.replace(old, new))


def export(app):
    if app.exists():
        for child in app.iterdir():
            if child.name != "target":
                shutil.rmtree(child) if child.is_dir() else child.unlink()
    else:
        app.mkdir(parents=True)
    archive = subprocess.run(["git", "-C", str(REPO), "archive", "HEAD"], check=True, capture_output=True).stdout
    subprocess.run(["tar", "-x", "-C", str(app)], input=archive, check=True)
    if not (app / "target").exists() and (REPO / "target").exists():
        subprocess.run(["cp", "-c", "-R", str(REPO / "target"), str(app / "target")], check=True)


def patch(app):
    main = app / "src/main.rs"
    text = main.read_text()
    main.write_text(text[: text.index("\nfn main() {")] + MAIN)
    panel = app / "src/panel.rs"
    replace_once(panel, "    pub fn is_watched(&self) -> bool {\n        self.window", "    pub fn is_watched(&self) -> bool {\n        true || self.window")
    replace_once(panel, "#[cfg(test)]\nmod tests {", PANEL)
    replace_once(app / "src/hear.rs", "#[cfg(test)]\nmod tests;", HEAR)
    profiles = app / "src/hear/list.rs"
    replace_once(profiles, "        self.open.get()\n", "        true\n")
    profiles.write_text(profiles.read_text() + LIST)


def window(source, out):
    image = rounded(source, 22, (255, 255, 255, 34))
    pad, blur, drop = 70, 34, 22
    canvas = Image.new("RGBA", (image.width + 2 * pad, image.height + 2 * pad), (0, 0, 0, 0))
    shadow = Image.new("RGBA", canvas.size, (0, 0, 0, 0))
    ImageDraw.Draw(shadow).rounded_rectangle((pad, pad + drop, pad + image.width, pad + drop + image.height), 22, fill=(0, 0, 0, 120))
    canvas.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(blur)))
    canvas.alpha_composite(image, (pad, pad))
    canvas.save(out, optimize=True)


def rounded(image, radius, border=None):
    image = image.convert("RGBA")
    mask = Image.new("L", image.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, image.width - 1, image.height - 1), radius, fill=255)
    image.putalpha(mask)
    if border:
        ImageDraw.Draw(image).rounded_rectangle((0, 0, image.width - 1, image.height - 1), radius, outline=border, width=2)
    return image


def enhancement_card(image):
    rgb = image.convert("RGB")
    runs, start = [], None
    for y in range(70, rgb.height):
        inside = rgb.getpixel((120, y))[0] >= 30
        if inside and start is None:
            start = y
        elif not inside and start is not None:
            runs.append((start, y - 1))
            start = None
    top, bottom = max(runs, key=lambda run: run[1] - run[0])
    row = (top + bottom) // 2
    xs = [x for x in range(rgb.width) if rgb.getpixel((x, row))[0] >= 30]
    return xs[0], top, xs[-1], bottom


def main():
    if len(sys.argv) != 3:
        sys.exit(USAGE)
    work, out = (Path(arg).resolve() for arg in sys.argv[1:])
    app, raw, voices = work / "app", work / "raw", work / "voices"
    speak(voices)
    export(app)
    patch(app)
    environment = dict(os.environ, CARGO_TARGET_DIR=str(app / "target"), MACOSX_DEPLOYMENT_TARGET="14.0")
    subprocess.run(["cargo", "build", "--release", "--quiet"], cwd=app, env=environment, check=True)
    shutil.rmtree(raw, ignore_errors=True)
    raw.mkdir(parents=True)
    out.mkdir(parents=True, exist_ok=True)
    subprocess.run([str(app / "target/release/mic-lift")], env=dict(os.environ, RENDER_OUT=str(raw), RENDER_VOICE=str(voices)), check=True, timeout=120)
    home = Image.open(raw / "window.tiff")
    window(home, out / "window.png")
    window(Image.open(raw / "tune.tiff"), out / "tune.png")
    window(Image.open(raw / "profiles.tiff"), out / "profiles.png")
    x0, y0, x1, y1 = enhancement_card(home)
    rounded(home.crop((x0 - 12, y0 - 12, x1 + 13, y1 + 13)), 30).save(out / "enhancement.png", optimize=True)
    for name in ["window", "enhancement", "tune", "profiles"]:
        size = Image.open(out / f"{name}.png").size
        print(f"{out / name}.png: {size[0]}x{size[1]}")


main()
