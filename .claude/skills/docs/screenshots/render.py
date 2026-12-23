import os
import shutil
import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

REPO = Path(__file__).resolve().parents[4]
USAGE = "usage: render.py <scratch folder> <voice folder with normal.aiff, short.aiff, soft.aiff, loud.aiff> <output folder>"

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
        let setup = app.ivars().setup.get_or_init(|| Setup::new(&app, panel.root()));
        panel.demo_home();
        panel.hear.demo();
        panel.snapshot("window");
        setup.demo(panel);
        panel.snapshot("tune");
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
            let _: () = objc2::msg_send![&*view, cacheDisplayInRect: bounds, toBitmapImageRep: &*rep];
            let data: Retained<objc2_foundation::NSData> = objc2::msg_send![&*rep, TIFFRepresentation];
            let folder = std::env::var("RENDER_OUT").unwrap();
            std::fs::write(format!("{folder}/{name}.tiff"), data.to_vec()).unwrap();
        }
    }
}

#[cfg(test)]
mod tests {'''

SETUP = r'''impl Setup {
    pub fn demo(&self, panel: &crate::Panel) {
        self.open(Settings::default());
        panel.show_home(false);
        let voices = std::env::var("RENDER_VOICE").unwrap();
        let rate = 22050.;
        let mut seed = 342u32;
        let mut s = self.state.borrow_mut();
        for (n, step) in Step::ALL.iter().copied().enumerate() {
            let voice: Vec<f32> = match n {
                0 => vec![],
                _ => std::fs::read(format!("{voices}/{}.aiff", ["", "normal", "short", "soft", "loud"][n])).unwrap()[4096..]
                    .chunks_exact(2)
                    .map(|p| i16::from_be_bytes([p[0], p[1]]) as f32 / 32768.)
                    .collect(),
            };
            s.begin(step, rate);
            for t in 0..400 {
                let chunk: Vec<f32> = (0..1323)
                    .map(|i| {
                        let j = (t * 1323 + i) as isize - 13230;
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        let room = (seed as f32 / 4294967296. - 0.5) * 0.00138;
                        let x = if j < 0 { 0. } else { voice.get(j as usize).copied().unwrap_or(0.) };
                        x * [0., 0.055, 0.055, 0.015, 0.27][n] + room
                    })
                    .collect();
                s.feed(&chunk);
                if s.active() != Some(step) {
                    break;
                }
            }
            assert!(s.recorded(step), "take {n} was not recorded");
        }
        drop(s);
        self.compare();
        while self.state.borrow().job.is_some() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            self.tick();
        }
        assert!(!self.state.borrow().rounds.is_empty(), "{}", self.state.borrow().message);
        self.like(1);
        self.like(4);
    }
}

#[cfg(test)]
mod tests {'''


HEAR = r'''impl Hear {
    pub fn demo(&self) {
        let voices = std::env::var("RENDER_VOICE").unwrap();
        let voice: Vec<f32> = std::fs::read(format!("{voices}/normal.aiff")).unwrap()[4096..]
            .chunks_exact(2)
            .map(|p| i16::from_be_bytes([p[0], p[1]]) as f32 / 32768. * 0.055)
            .collect();
        let mut s = self.state.borrow_mut();
        s.clip = Arc::new(tune::resample(&voice, 22050., RATE));
        s.measure();
        drop(s);
        self.render();
    }
}

#[cfg(test)]
mod tests {'''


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
    replace_once(app / "src/setup.rs", "#[cfg(test)]\nmod tests {", SETUP)
    replace_once(app / "src/hear.rs", "#[cfg(test)]\nmod tests {", HEAR)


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
    top, bottom = runs[-2]
    row = (top + bottom) // 2
    xs = [x for x in range(rgb.width) if rgb.getpixel((x, row))[0] >= 30]
    return xs[0], top, xs[-1], bottom


def main():
    if len(sys.argv) != 4:
        sys.exit(USAGE)
    work, voices, out = (Path(arg).resolve() for arg in sys.argv[1:])
    app, raw = work / "app", work / "raw"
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
    x0, y0, x1, y1 = enhancement_card(home)
    rounded(home.crop((x0 - 12, y0 - 12, x1 + 13, y1 + 13)), 30).save(out / "enhancement.png", optimize=True)
    for name in ["window", "enhancement", "tune"]:
        size = Image.open(out / f"{name}.png").size
        print(f"{out / name}.png: {size[0]}x{size[1]}")


main()
