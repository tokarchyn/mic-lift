use super::{
    State,
    choice::{COLUMNS, Choice, Look, NAME_X},
    motion,
};
use crate::{
    App,
    canvas::{Board, Label, ink, symbol, white},
    dates,
    library::{Kind, Library, Naming, Row},
    panel::{accent, rect, secondary},
    plate::{PICKER_EDGE, Plate, Shape, Skin},
    profile::Profile,
    store::Shelf,
    waveform::Waveform,
};
use objc2::{
    MainThreadOnly, Message,
    rc::Retained,
    runtime::{ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::*;
use objc2_foundation::{NSPoint, NSRect, NSRectEdge, NSSize, NSString, ns_string};
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};

const WIDTH: f64 = 524.;
const INSET: f64 = 6.;
const ROW: f64 = WIDTH - 2. * INSET;
const HEADER: f64 = 46.;
const CAPTIONS: f64 = 19.;
const SECTION: f64 = 29.;
const FOOTER: f64 = 39.;
const TALLEST: f64 = 404.;
const NAMING: f64 = 38.;
const SIDE: f64 = 48.;
const TRACE: f64 = 190.;
const WIDEST_TITLE: f64 = 330.;
const SAME_CLICK: Duration = Duration::from_millis(300);
const LANDING: f64 = 0.8;
const TIP: &str = "Switch profiles or go back to settings you used earlier";
const CHEVRONS: &str = "chevron.up.chevron.down";
const NOTHING_EARLIER: &str = "When you move on to other settings, the ones you were using appear here, so you can always go back.";
const OWN_LOUDNESS: &str =
    "Every microphone has its own loudness, so expect to adjust Boost and Threshold after copying.";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum View {
    #[default]
    Rows,
    Naming(usize),
    Copying,
}

struct NameField {
    field: Retained<NSTextField>,
    cancel: Retained<Plate>,
    save: Retained<Plate>,
    renamed: Option<u32>,
}

#[derive(Default)]
struct Content {
    rows: Vec<Row>,
    shelves: Vec<Shelf>,
    view: View,
    choices: Vec<Retained<Choice>>,
    name: Option<NameField>,
    play: Option<Retained<Plate>>,
    trace: Option<Retained<Waveform>>,
    scroll: Option<Retained<NSScrollView>>,
    shown: Vec<Retained<NSView>>,
}

pub struct List {
    app: Retained<App>,
    pub opener: Retained<Plate>,
    popover: Retained<NSPopover>,
    page: Retained<Board>,
    content: RefCell<Content>,
    replaced: RefCell<Vec<Retained<NSView>>>,
    open: Cell<bool>,
    closed: Cell<Option<Instant>>,
}

impl List {
    pub fn new(app: &App) -> Self {
        let mtm = app.mtm();
        let popover = NSPopover::new(mtm);
        popover.setBehavior(NSPopoverBehavior::Transient);
        popover.setAppearance(
            NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref(),
        );
        popover.setDelegate(Some(ProtocolObject::from_ref(app)));
        let page = Board::new(mtm, rect(0., 0., WIDTH, HEADER));
        let controller = NSViewController::new(mtm);
        controller.setView(&page);
        popover.setContentViewController(Some(&controller));
        Self {
            app: app.retain(),
            opener: Plate::new(
                app,
                "",
                CHEVRONS,
                sel!(openProfiles:),
                Skin::PICKER,
                Shape::PICKER,
            ),
            popover,
            page,
            content: RefCell::default(),
            replaced: RefCell::default(),
            open: Cell::new(false),
            closed: Cell::new(None),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.get()
    }

    pub fn is_naming(&self) -> bool {
        self.is_open() && matches!(self.content.borrow().view, View::Naming(_))
    }

    pub fn has_focused_button(&self) -> bool {
        self.page
            .window()
            .and_then(|window| window.firstResponder())
            .is_some_and(|first| first.downcast_ref::<NSButton>().is_some())
    }

    pub fn is_open_or_closed_by_this_click(&self) -> bool {
        let closed = self.closed.get();
        self.is_open() || closed.is_some_and(|closed| closed.elapsed() < SAME_CLICK)
    }

    pub(super) fn prepare(&self, shelves: Vec<Shelf>, s: &State) {
        let shown = std::mem::take(&mut self.content.borrow_mut().shown);
        self.content.replace(Content {
            rows: s.library.rows(s.profile, dates::stamp),
            shelves,
            shown,
            ..Content::default()
        });
        self.build(s);
    }

    pub fn show(&self) {
        self.open.set(true);
        self.popover.showRelativeToRect_ofView_preferredEdge(
            self.opener.bounds(),
            &self.opener,
            NSRectEdge::MinY,
        );
        if let Some(window) = self.page.window() {
            window.makeKeyWindow();
            window.makeFirstResponder(None);
        }
    }

    pub fn show_menu(&self, sender: &Plate) {
        let mtm = self.app.mtm();
        let menu = NSMenu::new(mtm);
        for (title, action) in [
            ("Rename…", sel!(renameProfile:)),
            ("Move to Earlier", sel!(releaseProfile:)),
        ] {
            let item = unsafe {
                menu.addItemWithTitle_action_keyEquivalent(
                    &NSString::from_str(title),
                    Some(action),
                    ns_string!(""),
                )
            };
            unsafe { item.setTarget(Some(&self.app)) };
            item.setTag(sender.tag());
        }
        let below = NSPoint::new(0., sender.bounds().size.height + 4.);
        menu.popUpMenuPositioningItem_atLocation_inView(None, below, Some(sender));
    }

    pub fn close(&self) {
        if self.is_open() {
            self.popover.close();
        }
    }

    pub fn will_close(&self) {
        self.open.set(false);
        self.closed.set(Some(Instant::now()));
        self.opener.wear(Skin::PICKER);
    }

    pub fn row(&self, tag: usize) -> Option<Row> {
        self.content.borrow().rows.get(tag).cloned()
    }

    pub fn borrowed(&self, tag: usize) -> Option<Row> {
        let content = self.content.borrow();
        let mut rows = content.shelves.iter().flat_map(|shelf| &shelf.rows);
        rows.nth(tag).cloned()
    }

    pub fn beside(&self, heard: Profile, by: isize) -> Option<Row> {
        let content = self.content.borrow();
        if content.view != View::Rows {
            return None;
        }
        let last = content.rows.len().checked_sub(1)?;
        let current = current_in(&content.rows, heard).unwrap_or(0);
        let next = current.saturating_add_signed(by).min(last);
        (next != current).then(|| content.rows[next].clone())
    }

    pub(super) fn rearrange(&self, s: &State, landed: Option<Profile>) {
        if !self.is_open() {
            return;
        }
        {
            let mut content = self.content.borrow_mut();
            content.rows = s.library.rows(s.profile, dates::stamp);
            content.view = View::Rows;
        }
        self.rebuild(s);
        if let Some(profile) = landed {
            self.reveal(profile);
            self.flash(profile);
        }
    }

    pub(super) fn show_rows(&self, s: &State) {
        self.content.borrow_mut().view = View::Rows;
        self.rebuild(s);
        self.reveal(s.profile);
    }

    pub(super) fn show_shelves(&self, s: &State) {
        self.content.borrow_mut().view = View::Copying;
        self.rebuild(s);
    }

    pub(super) fn show_naming(&self, tag: usize, s: &State) {
        self.content.borrow_mut().view = View::Naming(tag);
        self.rebuild(s);
        let content = self.content.borrow();
        if let Some(name) = &content.name {
            name.field.scrollRectToVisible(name.field.bounds());
            unsafe { name.field.selectText(None) };
        }
    }

    pub(super) fn named(&self) -> Option<(Row, String)> {
        let content = self.content.borrow();
        let View::Naming(tag) = content.view else {
            return None;
        };
        let name = content.name.as_ref()?.field.stringValue().to_string();
        Some((content.rows.get(tag)?.clone(), name))
    }

    fn rebuild(&self, s: &State) {
        let offset = self.scrolled();
        self.build(s);
        if let Some(offset) = offset {
            self.scroll_to(offset);
        }
        if let Some(window) = self.page.window() {
            window.makeFirstResponder(None);
        }
        self.render(s);
    }

    fn scrolled(&self) -> Option<f64> {
        let content = self.content.borrow();
        let scroll = content.scroll.as_ref()?;
        Some(scroll.contentView().bounds().origin.y)
    }

    fn scroll_to(&self, y: f64) {
        let content = self.content.borrow();
        if let Some(scroll) = &content.scroll
            && let Some(document) = scroll.documentView()
        {
            let furthest = document.frame().size.height - scroll.frame().size.height;
            document.scrollPoint(NSPoint::new(0., y.min(furthest).max(0.)));
        }
    }

    pub fn reveal(&self, profile: Profile) {
        let content = self.content.borrow();
        if let Some(choice) =
            current_in(&content.rows, profile).and_then(|i| content.choices.get(i))
        {
            let around = NSRect::new(
                NSPoint::new(0., -SECTION),
                NSSize::new(1., choice.bounds().size.height + SECTION),
            );
            choice.scrollRectToVisible(around);
        }
    }

    fn flash(&self, profile: Profile) {
        let content = self.content.borrow();
        let Some(choice) = current_in(&content.rows, profile).and_then(|i| content.choices.get(i))
        else {
            return;
        };
        if motion(Duration::ZERO).is_none() {
            return;
        }
        let Some(document) = (unsafe { choice.superview() }) else {
            return;
        };
        let glow = NSBox::new(self.app.mtm());
        glow.setBoxType(NSBoxType::Custom);
        glow.setTitlePosition(NSTitlePosition::NoTitle);
        glow.setBorderWidth(0.);
        glow.setCornerRadius(7.);
        glow.setFillColor(&accent().colorWithAlphaComponent(0.35));
        glow.setFrame(choice.frame());
        document.addSubview_positioned_relativeTo(&glow, NSWindowOrderingMode::Below, Some(choice));
        NSAnimationContext::beginGrouping();
        NSAnimationContext::currentContext().setDuration(LANDING);
        glow.animator().setAlphaValue(0.);
        NSAnimationContext::endGrouping();
    }

    pub(super) fn render(&self, s: &State) {
        self.show_title(&s.library.title(s.profile, dates::stamp));
        if !self.is_open() {
            return;
        }
        let lost = {
            let content = self.content.borrow();
            content.view == View::Rows && current_in(&content.rows, s.profile).is_none()
        };
        if lost {
            self.rearrange(s, None);
            return;
        }
        let content = self.content.borrow();
        self.show_looks(&content, s);
        if let (Some(play), Some(trace), Some(take)) = (&content.play, &content.trace, &s.take) {
            let (title, symbol) = if s.is_playing() {
                ("Stop", "stop.fill")
            } else {
                ("Play", "play.fill")
            };
            play.dress(title, symbol, Skin::LINK);
            let levels: Vec<f32> = take.analysis.points.iter().map(|p| p.output).collect();
            trace.show(&levels);
        }
        drop(content);
        self.show_name(&s.library);
        self.track(s);
    }

    fn show_title(&self, title: &str) {
        let skin = if self.is_open() {
            Skin::PICKER_OPEN
        } else {
            Skin::PICKER
        };
        self.opener.dress(title, CHEVRONS, skin);
        self.opener.describe(&format!("Profile, {title}"), TIP);
        let mut frame = self.opener.frame();
        let end = frame.origin.x + frame.size.width;
        frame.size.width = (self.opener.natural_width() + 2. * PICKER_EDGE + 1.).min(WIDEST_TITLE);
        frame.origin.x = end - frame.size.width;
        self.opener.setFrame(frame);
    }

    pub(super) fn track(&self, s: &State) {
        if !self.is_open() {
            return;
        }
        if let Some(trace) = &self.content.borrow().trace {
            let share = if s.is_playing() {
                s.position() as f64 / s.clip.len().max(1) as f64
            } else {
                0.
            };
            trace.mark_played(share);
        }
    }

    fn show_looks(&self, content: &Content, s: &State) {
        if content.view == View::Copying {
            let rows = content.shelves.iter().flat_map(|shelf| &shelf.rows);
            for (choice, row) in content.choices.iter().zip(rows) {
                choice.wear(Look::new(&row.title, "", row.profile, s.profile));
            }
            return;
        }
        let current = current_in(&content.rows, s.profile);
        for (choice, (i, row)) in content.choices.iter().zip(content.rows.iter().enumerate()) {
            choice.wear(look(row, s.profile, current == Some(i)));
        }
    }

    pub(super) fn show_name(&self, library: &Library) {
        let content = self.content.borrow();
        let Some(name) = &content.name else {
            return;
        };
        let typed = name.field.stringValue().to_string();
        let naming = library.naming(&typed, name.renamed);
        let (title, ready) = match &naming {
            Naming::Empty | Naming::Free if name.renamed.is_some() => ("Rename".into(), true),
            Naming::Empty | Naming::Free => ("Save".into(), true),
            Naming::InUse => ("Name in use".into(), false),
            Naming::Replaces(taken) => (format!("Replace {taken}"), true),
        };
        let ready = ready && naming != Naming::Empty;
        let skin = if ready { Skin::PRIMARY } else { Skin::RAISED };
        name.save.dress(&title, "", skin);
        name.save.setEnabled(ready);
        let width = (name.save.natural_width() + 24.).min(190.);
        let mut frame = name.save.frame();
        frame.origin.x = ROW - INSET - width;
        frame.size.width = width;
        name.save.setFrame(frame);
        let mut cancel = name.cancel.frame();
        cancel.origin.x = frame.origin.x - 6. - cancel.size.width;
        name.cancel.setFrame(cancel);
        let mut field = name.field.frame();
        field.size.width = cancel.origin.x - 6. - field.origin.x;
        name.field.setFrame(field);
    }

    fn build(&self, s: &State) {
        let old = std::mem::take(&mut self.content.borrow_mut().shown);
        for view in &old {
            view.removeFromSuperview();
        }
        self.replaced.replace(old);
        let mut content = self.content.borrow_mut();
        let content = &mut *content;
        content.choices.clear();
        content.name = None;
        content.play = None;
        content.trace = None;
        let copying = content.view == View::Copying;
        self.build_header(content, copying, s);
        self.build_captions(content);
        let document = Board::new(self.app.mtm(), rect(0., 0., WIDTH, 0.));
        let height = if copying {
            self.build_shelves(content, &document)
        } else {
            self.build_rows(content, &document)
        };
        document.setFrameSize(NSSize::new(WIDTH, height));
        let shown = height.min(TALLEST);
        let scroll = NSScrollView::new(self.app.mtm());
        scroll.setFrame(rect(0., HEADER + CAPTIONS, WIDTH, shown));
        scroll.setDrawsBackground(false);
        scroll.setHasVerticalScroller(true);
        scroll.setScrollerStyle(NSScrollerStyle::Overlay);
        scroll.setAutohidesScrollers(true);
        scroll.setDocumentView(Some(&document));
        self.add(content, &scroll);
        content.scroll = Some(scroll);
        let mut height = HEADER + CAPTIONS + shown;
        if !copying && !content.shelves.is_empty() {
            self.build_footer(content, height);
            height += FOOTER;
        }
        self.page.setFrameSize(NSSize::new(WIDTH, height));
        self.popover.setContentSize(NSSize::new(WIDTH, height));
    }

    fn add(&self, content: &mut Content, view: &NSView) {
        self.page.addSubview(view);
        content.shown.push(view.retain());
    }

    fn header_label(&self, content: &mut Content, text: &str, x: f64, width: f64) -> Label {
        let bold = NSFont::systemFontOfSize_weight(13., unsafe { NSFontWeightSemibold });
        let label = self
            .page
            .label(text, &bold, &ink(0xf4f4f6), (x, HEADER / 2., width));
        content.shown.push(label.clone().into_super().into_super());
        label
    }

    fn build_header(&self, content: &mut Content, copying: bool, s: &State) {
        let microphone = if s.library.microphone.is_empty() {
            "this microphone"
        } else {
            &s.library.microphone
        };
        if copying {
            let title = format!("Copy to {microphone}");
            let back = Plate::new(
                &self.app,
                &title,
                "chevron.left",
                sel!(leaveCopying:),
                Skin::HEADING,
                Shape {
                    font: 13.,
                    ..Shape::SMALL
                },
            );
            back.describe("Back to profiles", "Back to profiles");
            let width = (back.natural_width() + 16.).min(WIDTH - 32.);
            self.page.place(&back, 16., HEADER / 2., width, 26.);
            content
                .shown
                .push(back.clone().into_super().into_super().into_super());
            return;
        }
        let title = if s.library.microphone.is_empty() {
            "Profiles"
        } else {
            microphone
        };
        if s.take.is_none() || s.is_recording() {
            self.header_label(
                content,
                title,
                INSET + NAME_X,
                WIDTH - 2. * (INSET + NAME_X),
            );
            return;
        }
        let play = Plate::new(
            &self.app,
            "Stop",
            "stop.fill",
            sel!(playProfiles:),
            Skin::LINK,
            Shape::SMALL,
        );
        let tip = "Loops your last recording, so you hear each row as you choose it (Space)";
        play.setToolTip(Some(&NSString::from_str(tip)));
        let width = play.natural_width() + 20.;
        let x = WIDTH - INSET - 4. - width;
        self.page.place(&play, x, HEADER / 2., width, 26.);
        content
            .shown
            .push(play.clone().into_super().into_super().into_super());
        let trace = Waveform::new(self.app.mtm(), NSRect::ZERO);
        self.page
            .place(&trace, x - 10. - TRACE, HEADER / 2., TRACE, 24.);
        content.shown.push(trace.clone().into_super());
        let name = INSET + NAME_X;
        self.header_label(content, title, name, x - 22. - TRACE - name);
        content.play = Some(play);
        content.trace = Some(trace);
    }

    fn build_captions(&self, content: &mut Content) {
        let small = NSFont::systemFontOfSize(11.);
        for (name, end) in COLUMNS {
            let width = 64.;
            let at = (INSET + end - width, HEADER + 7., width);
            let label = self.page.label(name, &small, &ink(0xb6b6ba), at);
            label.setAlignment(NSTextAlignment::Right);
            label.setAccessibilityElement(false);
            content.shown.push(label.into_super().into_super());
        }
    }

    fn heading(document: &Board, text: &str, y: f64) -> f64 {
        let font = NSFont::systemFontOfSize_weight(11., unsafe { NSFontWeightSemibold });
        let at = (INSET + NAME_X, y + 18., WIDTH - 2. * NAME_X);
        document.label(text, &font, &ink(0xb6b6ba), at);
        y + SECTION
    }

    fn note(&self, document: &Board, text: &str, y: f64) -> f64 {
        let width = WIDTH - 2. * (INSET + NAME_X);
        let note = NSTextField::wrappingLabelWithString(&NSString::from_str(text), self.app.mtm());
        note.setFont(Some(&NSFont::systemFontOfSize(12.)));
        note.setTextColor(Some(&secondary()));
        note.setSelectable(false);
        note.setPreferredMaxLayoutWidth(width);
        let height = note.fittingSize().height.ceil();
        note.setFrame(rect(INSET + NAME_X - 2., y + 2., width + 4., height));
        document.addSubview(&note);
        y + 2. + height + 10.
    }

    fn build_rows(&self, content: &mut Content, document: &Board) -> f64 {
        let mut y = 0.;
        let mut section = Kind::Now;
        let naming = match content.view {
            View::Naming(tag) => Some(tag),
            _ => None,
        };
        for (i, row) in content.rows.iter().enumerate() {
            let next = match row.kind {
                Kind::Named(_) => Kind::Default,
                kind => kind,
            };
            if next != section {
                let name = if next == Kind::Earlier {
                    "Earlier"
                } else {
                    "Profiles"
                };
                y = Self::heading(document, name, y);
                section = next;
            }
            let look = look(row, row.profile, false);
            let height = look.height();
            let choice = Choice::new(&self.app, sel!(pickProfile:), i, look);
            if naming == Some(i) {
                content.name = Some(self.build_name(document, row, y));
                y += NAMING;
            } else {
                choice.setFrame(rect(INSET, y, ROW, height));
                document.addSubview(&choice);
                self.build_side(document, row, i, y + height / 2.);
                y += height;
            }
            content.choices.push(choice);
        }
        if section != Kind::Earlier {
            y = Self::heading(document, "Earlier", y);
            y = self.note(document, NOTHING_EARLIER, y);
        }
        y + INSET
    }

    fn build_side(&self, document: &Board, row: &Row, tag: usize, middle: f64) {
        let side = |title: &str, symbol, action: Sel, label: String, tip: &str| {
            let button = Plate::new(&self.app, title, symbol, action, Skin::PLAIN, Shape::SMALL);
            button.setTag(tag as isize);
            button.describe(&label, tip);
            let x = INSET + ROW - 3. - SIDE;
            document.place(&button, x, middle, SIDE, 24.);
        };
        match row.kind {
            Kind::Default => {}
            Kind::Named(_) => side(
                "",
                "ellipsis",
                sel!(manageProfile:),
                format!("More for {}", row.title),
                "Rename or move to Earlier",
            ),
            Kind::Now | Kind::Earlier => side(
                "Save…",
                "",
                sel!(nameProfile:),
                format!("Save {} as a profile", row.title),
                "Keep as a profile",
            ),
        }
    }

    fn build_name(&self, document: &Board, row: &Row, y: f64) -> NameField {
        let mtm = self.app.mtm();
        let middle = y + NAMING / 2.;
        let field = NSTextField::new(mtm);
        field.setBezeled(true);
        field.setBezelStyle(NSTextFieldBezelStyle::RoundedBezel);
        field.setFont(Some(&NSFont::systemFontOfSize(13.)));
        field.setPlaceholderString(Some(ns_string!("Name, such as Evening calls")));
        field.setAccessibilityLabel(Some(ns_string!("Profile name")));
        field.setStringValue(&NSString::from_str(&row.suggestion));
        field.setUsesSingleLineMode(true);
        if let Some(cell) = field.cell() {
            cell.setScrollable(true);
        }
        unsafe { field.setDelegate(Some(ProtocolObject::from_ref(&*self.app))) };
        document.place(&field, INSET + NAME_X - 6., middle, 200., 26.);
        let button = |title: &str, action, skin| {
            let button = Plate::new(&self.app, title, "", action, skin, Shape::SMALL);
            let width = button.natural_width() + 20.;
            document.place(&button, 0., middle, width, 26.);
            button
        };
        NameField {
            field,
            cancel: button("Cancel", sel!(stopNaming:), Skin::PLAIN),
            save: button("Save", sel!(keepProfile:), Skin::PRIMARY),
            renamed: match row.kind {
                Kind::Named(id) => Some(id),
                _ => None,
            },
        }
    }

    fn build_shelves(&self, content: &mut Content, document: &Board) -> f64 {
        let mut y = 0.;
        let mut tag = 0;
        for shelf in &content.shelves {
            y = Self::heading(document, &shelf.microphone, y);
            for row in &shelf.rows {
                let look = Look::new(&row.title, "", row.profile, row.profile);
                let height = look.height();
                let choice = Choice::new(&self.app, sel!(copyProfile:), tag, look);
                choice.setFrame(rect(INSET, y, ROW, height));
                document.addSubview(&choice);
                content.choices.push(choice);
                y += height;
                tag += 1;
            }
        }
        self.note(document, OWN_LOUDNESS, y + 8.)
    }

    fn build_footer(&self, content: &mut Content, y: f64) {
        let rule = self.page.surface(rect(0., y, WIDTH, 1.), &white(0.1), 0.);
        content.shown.push(rule.into_super());
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                ns_string!("Copy from another microphone"),
                Some(&self.app),
                Some(sel!(copyProfiles:)),
                self.app.mtm(),
            )
        };
        button.setBordered(false);
        button.setFont(Some(&NSFont::systemFontOfSize(12.)));
        button.setContentTintColor(Some(&secondary()));
        button.setAlignment(NSTextAlignment::Left);
        button.setImage(symbol("chevron.right").as_deref());
        button.setImagePosition(NSCellImagePosition::ImageRight);
        button.setImageHugsTitle(false);
        let x = INSET + NAME_X - 2.;
        self.page
            .place(&button, x, y + FOOTER / 2., WIDTH - x - 20., 30.);
        content.shown.push(button.into_super().into_super());
    }
}

fn current_in(rows: &[Row], heard: Profile) -> Option<usize> {
    rows.iter().position(|row| row.profile.sounds_like(heard))
}

fn look(row: &Row, heard: Profile, current: bool) -> Look {
    let detail = match row.kind {
        Kind::Now if current => "Now",
        Kind::Now => "Just now",
        _ => &row.detail,
    };
    Look::new(&row.title, detail, row.profile, heard).checked(current)
}
