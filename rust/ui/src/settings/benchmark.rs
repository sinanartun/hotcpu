//! The results of the benchmark: the best and the last runs, and publishing them.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hotcpu_core::benchmark::hardware::{self, Hardware};
use hotcpu_core::benchmark::leaderboard::{self, Machine, PAGE, Place, SITE};
use hotcpu_core::benchmark::{Run, Score, best, identity, score_text};
use hotcpu_core::log::Problem;
use hotcpu_core::settings::Settings;
use hotcpu_core::texts::Texts;
use hotcpu_core::theme::Color;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, SYSTEMTIME, WPARAM};
use windows::Win32::Globalization::{ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer};
use windows::core::{HSTRING, Result};

use super::publish::{Choice, PublishDialog};
use super::{ANSWERED, Builder, COPIED_TIMER, Shell, report};
use crate::canvas::{Align, Canvas, Font, LEFT_TO_RIGHT, Rect};
use crate::controls::{BOLD, Control, FONT, Look, Page, Role, Stretch, Tone, with};

const X: f32 = 20.0;
const WIDTH: f32 = 520.0;
const GAP: f32 = 6.0;
const BUTTON: f32 = 30.0;
/// The runs that the history shows.
const ROWS: usize = 4;

const TITLE: Font = Font::bold(11.5);
const SECTION: Font = Font::bold(9.5);
const SMALL: Font = Font::regular(8.25);
const BADGE: Font = Font::bold(8.0);
const SCORE: Font = Font::bold(26.0);
const UNIT: Font = Font::bold(11.0);

pub(super) struct BenchmarkPage {
    owner: Weak<Shell>,
    page: Rc<Page>,
    view: Rc<View>,
    title: Rc<Control>,
    status: Rc<Control>,
    subtitle: Rc<Control>,
    best: Rc<Control>,
    /// Run, publish, leaderboard, copy and folder.
    buttons: [Rc<Control>; 5],
    hint: Rc<Control>,
    history_title: Rc<Control>,
    clear: Rc<Control>,
    history: Rc<Control>,
    profile: Rc<Control>,
    name_title: Rc<Control>,
    name: Rc<Control>,
    /// How the last upload is going or went. It stays until there is a new result.
    outcome: RefCell<Option<(String, Tone)>>,
    /// While it is published.
    publishing: RefCell<Option<Upload>>,
    dialog: RefCell<Option<PublishDialog>>,
    answers: Arc<Mutex<Vec<Answer>>>,
}

struct Upload {
    run: Run,
    hardware: Hardware,
}

/// From other threads.
enum Answer {
    Found(Hardware, Option<Machine>),
    Published(std::result::Result<Place, Problem>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Status {
    Open,
    Ready,
    Missing,
}

/// What the pictures show.
struct View {
    look: Rc<Look>,
    settings: Rc<RefCell<Settings>>,
    runs: RefCell<Rc<Vec<Run>>>,
    status: Cell<Status>,
    rows: Rows,
}

/// Where the lines of the upper card start, and the heights.
struct Rows {
    badges: f32,
    score: f32,
    cpu: f32,
    pills: f32,
    height: f32,
    pill: f32,
    history: f32,
}

impl Rows {
    fn new(look: &Look) -> Self {
        let height = |font| look.text_height("X", font, 10_000.0);
        let pill = height(BADGE) + 5.0;
        let badges = 10.0;
        let score = badges + pill + 1.0;
        let cpu = score + height(SCORE);
        let pills = cpu + height(FONT) + 6.0;
        let history = (height(SMALL) + 10.0).max(26.0);
        Self { badges, score, cpu, pills, height: pills + pill + 12.0, pill, history }
    }
}

impl BenchmarkPage {
    pub fn build(builder: &Builder, page: &Rc<Page>) -> Result<Self> {
        let look = builder.look;
        let text = |key| look.text(key);
        let view = Rc::new(View {
            look: Rc::clone(look),
            settings: Rc::clone(&builder.shell.settings),
            runs: RefCell::default(),
            status: Cell::new(Status::Ready),
            rows: Rows::new(look),
        });
        // The places come with `arrange`.
        let nowhere = Rect::new(X, 0.0, 10.0, 10.0);
        let picture = |draw: fn(&View, &Canvas, Rect), stretch| {
            let view = Rc::clone(&view);
            page.picture("", Box::new(move |c: &Canvas, area: Rect| draw(&view, c, area)), nowhere, stretch)
        };

        let title = page.line(text("Bench_Title"), TITLE, Tone::Normal, X, 4.0)?;
        let status = picture(View::draw_status, Stretch::End)?;
        let subtitle = page.paragraph(text("Bench_Subtitle"), SMALL, Tone::Dim, nowhere)?;
        let best = picture(View::draw_best, Stretch::Width)?;
        let button = |text: &str, role| page.button_in(text, role, nowhere);
        let buttons = [
            button(text("Bench_Run"), Role::Main)?,
            button(text("Bench_Publish"), Role::Normal)?,
            button(&leaderboard_text(look), Role::Normal)?,
            button(text("Common_Copy"), Role::Normal)?,
            button(text("Common_Folder"), Role::Normal)?,
        ];
        let [run, publish, leaderboard, copy, folder] = &buttons;
        builder.on_change(run, |shell, parts| {
            shell.save_name(&parts.benchmark.name());
            shell.host.start_benchmark();
        });
        builder.on_change(publish, |shell, parts| parts.benchmark.publish(shell));
        builder.on_change(leaderboard, |shell, _| shell.host.open(PAGE));
        builder.on_change(copy, |shell, parts| parts.benchmark.copy(shell));
        builder.on_change(folder, |shell, _| open_folder(shell));
        let hint = page.paragraph("", SMALL, Tone::Dim, nowhere)?;

        let history_title = page.line(text("Bench_RecentRuns"), SECTION, Tone::Normal, X, 0.0)?;
        let clear = page.end_button(text("Common_Clear"), Role::Normal, nowhere)?;
        builder.on_change(&clear, |shell, parts| {
            if let Some(benchmark) = shell.host.benchmark() {
                benchmark.files.clear();
            }
            parts.benchmark.refresh(shell);
        });
        let history = picture(View::draw_history, Stretch::Width)?;

        let profile = format!("{} ({SITE})", text("Bench_Profile"));
        let profile = page.line(&profile, SECTION, Tone::Normal, X, 0.0)?;
        let name_title = page.paragraph(text("Bench_DisplayName"), SMALL, Tone::Dim, nowhere)?;
        let name = page.input(X, 0.0, 286.0)?;
        name.set_hint(&look.texts.format("Bench_NameExample", &["Gaming-PC"]), 64);
        Ok(Self {
            owner: Weak::clone(&builder.owner),
            page: Rc::clone(page),
            view,
            title,
            status,
            subtitle,
            best,
            buttons,
            hint,
            history_title,
            clear,
            history,
            profile,
            name_title,
            name,
            outcome: RefCell::default(),
            publishing: RefCell::default(),
            dialog: RefCell::default(),
            answers: Arc::default(),
        })
    }

    pub fn load(&self, settings: &Settings) {
        self.name.set_text(&settings.benchmark_display_name);
    }

    pub fn name(&self) -> String {
        self.name.text().trim().into()
    }

    /// Looks for new results and whether the benchmark is open.
    pub fn refresh(&self, shell: &Shell) {
        let Some(benchmark) = shell.host.benchmark() else { return };
        let runs = Rc::new(benchmark.files.history());
        let latest = |runs: &[Run]| runs.first().map(|run| run.result.finished_at_utc.clone());
        let before = self.view.runs.replace(Rc::clone(&runs));
        if latest(&before) != latest(&runs) && self.publishing.borrow().is_none() {
            *self.outcome.borrow_mut() = None;
        }
        self.view.status.set(match (benchmark.is_open(), shell.host.has_benchmark()) {
            (true, _) => Status::Open,
            (_, true) => Status::Ready,
            _ => Status::Missing,
        });
        self.show();
    }

    /// The unit or something else in the pictures has changed.
    pub fn redraw(&self) {
        [&self.status, &self.best, &self.history].into_iter().for_each(|picture| picture.redraw());
    }

    fn is_ranked(&self) -> bool {
        self.view.runs.borrow().first().is_some_and(|run| run.result.is_ranked())
    }

    fn show(&self) {
        let look = &self.view.look;
        let texts = &look.texts;
        let runs = Rc::clone(&self.view.runs.borrow());
        let status = self.view.status.get();
        let is_publishing = self.publishing.borrow().is_some();
        let [run, publish, leaderboard, copy, _] = &self.buttons;
        // Windows takes the keyboard away from a button that is turned off.
        let following = [(run, leaderboard), (publish, leaderboard), (copy, leaderboard), (&self.clear, &self.name)];
        let had_focus = following.into_iter().find(|(button, _)| button.has_focus());
        run.set_enabled(status == Status::Ready);
        run.set_text(texts.get(if status == Status::Open { "Bench_Open" } else { "Bench_Run" }));
        publish.set_enabled(self.is_ranked() && !is_publishing);
        publish.set_text(texts.get(if is_publishing { "Bench_Publishing" } else { "Bench_Publish" }));
        copy.set_enabled(!runs.is_empty());
        self.clear.set_enabled(!runs.is_empty());
        if let Some((_, next)) = had_focus.filter(|(button, _)| !button.is_enabled()) {
            next.focus();
        }

        let (hint, tone) = self.outcome.borrow().clone().unwrap_or_else(|| {
            let hint = match status {
                Status::Missing => texts.format("Bench_EngineMissingTip", &["cargo build --release"]),
                Status::Open => texts.get("Bench_OpenTip").into(),
                Status::Ready if !runs.is_empty() && !self.is_ranked() => texts.get("Bench_RetiredHint").into(),
                Status::Ready => texts.format("Bench_PublishHint", &[&format!("{SITE}/leaderboard")]),
            };
            (hint, Tone::Dim)
        });
        self.hint.set_text(&hint);
        self.hint.set_tone(tone);

        // For screen readers.
        self.status.set_text(&self.view.status_text());
        let summary = |run: &Run| run.summary(texts, self.view.settings.borrow().unit());
        self.best.set_text(&best(&runs).map_or_else(|| texts.get("Bench_NoResult").into(), summary));
        let scores: Vec<_> = runs.iter().take(ROWS).map(|run| run.result.text(texts)).collect();
        self.history.set_text(&scores.join("\r\n"));
        self.arrange();
        self.redraw();
    }

    /// Puts everything below each other. The heights come from the texts.
    fn arrange(&self) {
        let room = || Some(self.page.width_between(X)).filter(|&width| width > 0.0).map_or(WIDTH, |w| w.min(WIDTH));
        let width = room();
        self.arrange_in(width);
        // The scroll bar has come or gone.
        if room() != width {
            self.arrange_in(room());
        }
    }

    fn arrange_in(&self, room: f32) {
        let look = &self.view.look;
        let rows = &self.view.rows;
        let height = |text: &str, font| look.text_height(text, font, room);
        let mut y = 4.0;

        let pill = (look.text_width(&self.view.status_text(), BADGE) + 16.0).ceil();
        let title = height(&self.title.text(), TITLE);
        let status_height = rows.pill + 1.0;
        self.page.put(&self.status, Rect::new(X, y + (title - status_height) / 2.0, pill, status_height));
        y += title + 3.0;
        let subtitle = height(&self.subtitle.text(), SMALL);
        self.page.put(&self.subtitle, Rect::new(X, y, room, subtitle));
        y += subtitle + 8.0;
        self.page.put(&self.best, Rect::new(X, y, room, rows.height));
        y += rows.height + 10.0;

        let mut left = 0.0;
        for (button, width) in self.buttons.iter().zip(self.button_widths(room)) {
            if left > 0.0 && left + width > room {
                left = 0.0;
                y += BUTTON + GAP;
            }
            self.page.put(button, Rect::new(X + left, y, width, BUTTON));
            left += width + GAP;
        }
        y += BUTTON + 6.0;
        let hint = height(&self.hint.text(), SMALL);
        self.page.put(&self.hint, Rect::new(X, y, room, hint));
        y += hint + 9.0;

        let clear = (look.text_width(look.text("Common_Clear"), FONT) + 16.0).max(66.0);
        self.page.put(&self.clear, Rect::new(X, y, clear, 24.0));
        let line = |control: &Control, y: f32| {
            let text = control.text();
            let area = Rect::new(X, y, look.text_width(&text, SECTION) + 2.0, height(&text, SECTION));
            self.page.put(control, area);
            area.h
        };
        let title = height(&self.history_title.text(), SECTION);
        line(&self.history_title, y + (24.0 - title) / 2.0);
        y += 28.0;
        let history = rows.history * ROWS as f32 + 12.0;
        self.page.put(&self.history, Rect::new(X, y, room, history));
        y += history + 12.0;

        y += line(&self.profile, y) + 3.0;
        let name = height(&self.name_title.text(), SMALL);
        self.page.put(&self.name_title, Rect::new(X, y, room, name));
        y += name + 4.0;
        self.page.put(&self.name, Rect::new(X, y, 286.0, 28.0));
        self.page.set_height(y + 28.0 + 6.0);
    }

    /// As wide as their texts need, in all states. When there is too little room, buttons that have
    /// more than they need give it back.
    fn button_widths(&self, room: f32) -> [f32; 5] {
        let look = &self.view.look;
        let widest =
            |keys: &[&str], font| keys.iter().map(|key| look.text_width(look.text(key), font)).fold(0.0, f32::max);
        let texts = [
            widest(&["Bench_Run", "Bench_Open"], BOLD),
            widest(&["Bench_Publish", "Bench_Publishing"], FONT),
            look.text_width(&leaderboard_text(look), FONT),
            widest(&["Common_Copy", "Common_Copied"], FONT),
            widest(&["Common_Folder"], FONT),
        ];
        let usual = [134.0, 118.0, 118.0, 66.0, 60.0];
        let mut widths: [f32; 5] = std::array::from_fn(|i| (texts[i] + 16.0).max(usual[i]));
        let excess = widths.iter().sum::<f32>() - (room - 4.0 * GAP);
        let spare: [f32; 5] = std::array::from_fn(|i| (widths[i] - texts[i] - 6.0).max(0.0));
        let all_spare: f32 = spare.iter().sum();
        if excess > 0.0 && all_spare >= excess {
            for (width, spare) in widths.iter_mut().zip(spare) {
                *width -= excess * spare / all_spare;
            }
        }
        widths.map(f32::floor)
    }

    fn copy(&self, shell: &Shell) {
        let runs = Rc::clone(&self.view.runs.borrow());
        let Some(run) = runs.first() else { return };
        let summary = run.summary(&self.view.look.texts, shell.settings.borrow().unit());
        if let Err(e) = copy_text(shell.window.get(), &summary) {
            report("Copying the result failed", e);
            return self.set_outcome(shell.look.text("Bench_CopyFailed").into(), Tone::Bad);
        }
        self.buttons[3].set_text(shell.look.text("Common_Copied"));
        // SAFETY: a timer of our own window.
        unsafe { SetTimer(Some(shell.window.get()), COPIED_TIMER, 1800, None) };
    }

    pub fn end_copied(&self, shell: &Shell) {
        // SAFETY: as above.
        let _ = unsafe { KillTimer(Some(shell.window.get()), COPIED_TIMER) };
        self.buttons[3].set_text(shell.look.text("Common_Copy"));
    }

    fn set_outcome(&self, text: String, tone: Tone) {
        *self.outcome.borrow_mut() = Some((text, tone));
        self.show();
    }

    /// Looks what the leaderboard knows and what there is to publish. Then the user is asked.
    fn publish(&self, shell: &Shell) {
        let run = self.view.runs.borrow().first().cloned();
        let Some(run) = run.filter(|run| run.result.is_ranked() && self.publishing.borrow().is_none()) else { return };
        shell.save_name(&self.name());
        *self.publishing.borrow_mut() = Some(Upload { run, hardware: Hardware::default() });
        self.set_outcome(shell.look.texts.format("Bench_CheckingMachine", &[SITE]), Tone::Dim);
        self.on_another_thread(shell, || {
            std::thread::scope(|scope| {
                let hardware = scope.spawn(hardware::read);
                match identity::machine_id() {
                    Ok(id) => {
                        let machine = leaderboard::find(id);
                        Answer::Found(hardware.join().unwrap_or_default(), machine)
                    }
                    Err(problem) => Answer::Published(Err(problem)),
                }
            })
        });
    }

    fn on_another_thread(&self, shell: &Shell, work: impl FnOnce() -> Answer + Send + 'static) {
        let window = shell.window.get().0 as usize;
        let answers = Arc::clone(&self.answers);
        std::thread::spawn(move || {
            let answer = work();
            answers.lock().unwrap_or_else(PoisonError::into_inner).push(answer);
            // SAFETY: a window that is gone is refused.
            let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), ANSWERED, WPARAM(0), LPARAM(0)) };
        });
    }

    pub fn answered(&self, shell: &Shell) {
        let answers = std::mem::take(&mut *self.answers.lock().unwrap_or_else(PoisonError::into_inner));
        for answer in answers {
            match answer {
                Answer::Found(hardware, machine) => self.ask(shell, hardware, machine),
                Answer::Published(result) => self.published(shell, result),
            }
        }
    }

    /// Shows everything that would be published and asks for the name.
    fn ask(&self, shell: &Shell, hardware: Hardware, machine: Option<Machine>) {
        let is_first_time = machine.as_ref().is_some_and(|machine| !machine.registered);
        let known = machine.and_then(|machine| machine.display_name).unwrap_or_default();
        let name = Some(self.name()).filter(|name| !name.is_empty()).unwrap_or(known);
        let shares = shell.host.benchmark().is_some_and(|benchmark| benchmark.files.shares_hardware());
        let answer = Rc::new(RefCell::new(None));
        let chosen = Rc::clone(&answer);
        let done = with(&self.owner, move |shell: &Rc<Shell>| {
            if let Some(parts) = shell.parts.get() {
                let choice = chosen.borrow_mut().take();
                parts.benchmark.chosen(shell, choice);
            }
        });
        let on_answer = move |choice| {
            *answer.borrow_mut() = choice;
            done();
        };
        let dialog =
            PublishDialog::open(shell.window.get(), &shell.look, &name, is_first_time, &hardware, shares, on_answer);
        if let Some(upload) = &mut *self.publishing.borrow_mut() {
            upload.hardware = hardware;
        }
        match dialog {
            Ok(dialog) => *self.dialog.borrow_mut() = Some(dialog),
            Err(e) => {
                let text = shell.look.texts.format("Bench_UploadFailed", &[&e.message()]);
                report("Opening the question about the upload failed", e);
                self.publishing.take();
                self.set_outcome(text, Tone::Bad);
            }
        }
    }

    fn chosen(&self, shell: &Shell, choice: Option<Choice>) {
        drop(self.dialog.take());
        let Some(choice) = choice else {
            self.publishing.take();
            return self.set_outcome(shell.look.text("Bench_PublishCancelled").into(), Tone::Dim);
        };
        self.name.set_text(&choice.name);
        shell.save_name(&choice.name);
        let Some((run, hardware)) =
            self.publishing.borrow().as_ref().map(|upload| (upload.run.clone(), upload.hardware.clone()))
        else {
            return;
        };
        if let Some(benchmark) = shell.host.benchmark().filter(|_| !hardware.is_empty()) {
            benchmark.files.share_hardware(choice.shares_hardware);
        }
        self.set_outcome(shell.look.texts.format("Bench_Uploading", &[SITE]), Tone::Dim);
        self.on_another_thread(shell, move || {
            let hardware = choice.shares_hardware.then_some(&hardware);
            let publish = |id| leaderboard::publish(&run, id, &choice.name, hardware);
            Answer::Published(identity::machine_id().and_then(publish))
        });
    }

    fn published(&self, shell: &Shell, result: std::result::Result<Place, Problem>) {
        let Some(upload) = self.publishing.take() else { return };
        let texts = &shell.look.texts;
        match result {
            Ok(place) => {
                let key = if place.updated { "Bench_UpdatedAs" } else { "Bench_PublishedAs" };
                let name = place.display_name.unwrap_or_else(|| self.name());
                let best = score_text(place.best_score, &texts.culture);
                let values = [&name, &place.rank.to_string(), &best, &upload.run.result.text(texts)];
                self.set_outcome(texts.format(key, &values.map(String::as_str)), Tone::Good);
            }
            Err(problem) => {
                self.set_outcome(texts.format("Bench_UploadFailed", &[&problem.message]), Tone::Bad);
            }
        }
        // A run can have ended meanwhile.
        self.refresh(shell);
    }
}

/// With an arrow that points out of the window.
fn leaderboard_text(look: &Look) -> String {
    format!("{} {}", look.text("Bench_Leaderboard"), if look.is_right_to_left() { '↖' } else { '↗' })
}

fn open_folder(shell: &Shell) {
    let Some(benchmark) = shell.host.benchmark() else { return };
    let folder = &benchmark.files.0;
    match std::fs::create_dir_all(folder) {
        Ok(()) => shell.host.open(&folder.to_string_lossy()),
        Err(e) => report("Opening the folder of the results failed", e),
    }
}

/// Only one program can have it open, and those that watch it often do for a moment.
fn open_clipboard(window: HWND) -> Result<()> {
    const TRIES: usize = 10;
    for _ in 1..TRIES {
        // SAFETY: no preconditions. The caller closes it.
        if unsafe { OpenClipboard(Some(window)) }.is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // SAFETY: as above.
    unsafe { OpenClipboard(Some(window)) }
}

fn copy_text(window: HWND, text: &str) -> Result<()> {
    const CF_UNICODETEXT: u32 = 13;
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the memory is as long as the text, and belongs to Windows once it is on the clipboard.
    unsafe {
        open_clipboard(window)?;
        let copied = (|| {
            EmptyClipboard()?;
            let memory = GlobalAlloc(GMEM_MOVEABLE, size_of_val(text.as_slice()))?;
            let place = GlobalLock(memory).cast::<u16>();
            if place.is_null() {
                return Err(windows::core::Error::from_thread());
            }
            place.copy_from_nonoverlapping(text.as_ptr(), text.len());
            let _ = GlobalUnlock(memory);
            SetClipboardData(CF_UNICODETEXT, Some(HANDLE(memory.0)))
        })();
        let _ = CloseClipboard();
        copied.map(drop)
    }
}

/// When the run ended, on the user's clock: "23 Ara, 14:05".
fn time_text(score: &Score, texts: &Texts) -> String {
    let Some(utc) = score.finished_at() else { return score.finished_at_utc.clone() };
    let time = utc.local();
    let day =
        SYSTEMTIME { wYear: time.year as u16, wMonth: time.month as u16, wDay: time.day as u16, ..Default::default() };
    let format = if texts.language == "en-US" { "MMM dd" } else { "d MMM" };
    // Our Arabic is used in many countries, and the one of Saudi Arabia has another calendar.
    let culture = if texts.culture.language() == "ar" { "ar-EG" } else { &texts.culture.name };
    let mut date = [0u16; 64];
    // SAFETY: everything lives for the length of the call, and the buffer is as long as said.
    let length = unsafe {
        let flags = ENUM_DATE_FORMATS_FLAGS(0);
        GetDateFormatEx(&HSTRING::from(culture), flags, Some(&day), &HSTRING::from(format), Some(&mut date), None)
    };
    let date = String::from_utf16_lossy(&date[..usize::try_from(length - 1).unwrap_or(0)]);
    format!("{date}, {:02}:{:02}", time.hour, time.minute)
}

/// Where a label starts: the side where reading starts, or the other one.
#[derive(Clone, Copy, PartialEq)]
enum From {
    Start,
    End,
}

impl View {
    fn status_text(&self) -> String {
        let key = match self.status.get() {
            Status::Open => "Bench_Open",
            Status::Ready => "Bench_EngineReady",
            Status::Missing => "Bench_EngineMissing",
        };
        format!("● {}", self.look.text(key))
    }

    fn draw_status(&self, c: &Canvas, area: Rect) {
        let theme = self.look.theme();
        let color = match self.status.get() {
            Status::Open => theme.accent,
            Status::Ready if theme.is_dark => Color::rgb(74, 222, 128),
            Status::Ready => Color::rgb(16, 124, 65),
            Status::Missing if theme.is_dark => Color::rgb(248, 113, 113),
            Status::Missing => Color::rgb(185, 28, 28),
        };
        let badge = theme.badge(color, theme.background);
        c.fill(area, 4.0, badge.fill);
        c.text_in(&self.status_text(), BADGE, badge.text, area, Align::Center);
    }

    /// The face of a card. The bar in the accent color is for one with a result.
    fn draw_card(&self, c: &Canvas, area: Rect, has_bar: bool) {
        let theme = self.look.theme();
        let half = c.pixel() / 2.0;
        c.fill(area.inset(half, half), 5.0, theme.surface);
        if has_bar {
            let x = if self.look.is_right_to_left() { area.w - 4.0 } else { 1.0 };
            c.fill(Rect::new(x, 10.0, 3.0, area.h - 20.0), 0.0, theme.accent);
        }
        c.outline(area.inset(half, half), 5.0, theme.border, c.hairline());
    }

    /// A line of text at a distance from the side.
    fn text(&self, c: &Canvas, (text, font, color): (&str, Font, Color), from: From, x: f32, y: f32, area: Rect) {
        let width = c.measure(text, font).0;
        let is_left = (from == From::Start) != self.look.is_right_to_left();
        c.text(text, font, color, if is_left { x } else { area.w - x - width }, y);
    }

    /// The answer is where the next one can start.
    fn pill(
        &self,
        c: &Canvas,
        (text, color, is_filled): (&str, Color, bool),
        from: From,
        x: f32,
        y: f32,
        area: Rect,
    ) -> f32 {
        let theme = self.look.theme();
        let badge = theme.badge(color, theme.surface);
        let width = c.measure(text, BADGE).0 + 12.0;
        let is_left = (from == From::Start) != self.look.is_right_to_left();
        let place = Rect::new(if is_left { x } else { area.w - x - width }, y, width, self.rows.pill);
        let pale = color.with_alpha(if theme.is_dark { 20 } else { 14 }).over(theme.surface);
        c.fill(place, 4.0, if is_filled { badge.fill } else { pale });
        c.outline(place, 4.0, badge.border, c.hairline());
        c.text_in(text, BADGE, badge.text, place, Align::Center);
        x + width
    }

    fn draw_best(&self, c: &Canvas, area: Rect) {
        const PAD: f32 = 16.0;
        let (theme, texts, rows) = (self.look.theme(), &self.look.texts, &self.rows);
        let runs = Rc::clone(&self.runs.borrow());
        let (Some(latest), Some(best)) = (runs.first(), best(&runs)) else {
            self.draw_card(c, area, false);
            self.text(c, (texts.get("Bench_NoResult"), SECTION, theme.text), From::Start, PAD, 12.0, area);
            let top = 18.0 + c.measure("X", SECTION).1;
            let room = Rect::new(PAD + 2.0, top, area.w - 2.0 * PAD - 4.0, area.h - top);
            return c.paragraph(texts.get("Bench_NoResultText"), FONT, theme.dim_text, room);
        };
        self.draw_card(c, area, true);
        let score = &best.result;
        let unit = self.settings.borrow().unit();

        let title = format!("★ {}", texts.upper("Bench_BestPower"));
        self.text(c, (&title, BADGE, theme.accent), From::Start, PAD, rows.badges + 2.0, area);
        let last = texts.format("Bench_Last", &[&latest.result.text(texts)]);
        let next = self.pill(c, (&last, theme.accent, true), From::End, PAD, rows.badges, area) + 6.0;
        self.pill(c, (score.tier(texts), theme.text, false), From::End, next, rows.badges, area);

        let number = score.text(texts);
        self.text(c, (&number, SCORE, theme.accent), From::Start, PAD - 6.0, rows.score, area);
        let ((width, height), unit_height) = (c.measure(&number, SCORE), c.measure("X", UNIT).1);
        let y = rows.score + (height - unit_height) / 2.0 + 3.0;
        self.text(c, (texts.get("Bench_Apollo"), UNIT, theme.text), From::Start, PAD + width - 6.0, y, area);

        let cores = match score.physical_cores {
            1.. => format!("{}C/{}T", score.physical_cores, score.logical_processors),
            _ => format!("{}T", score.logical_processors),
        };
        let line = [score.cpu_name.clone(), cores, self.seconds(score), self.samples(score)].join("  ·  ");
        let line = format!("{LEFT_TO_RIGHT}{line}");
        let align = if self.look.is_right_to_left() { Align::Right } else { Align::Left };
        let room = Rect::new(PAD, rows.cpu, area.w - 2.0 * PAD, rows.pills - rows.cpu - 6.0);
        c.text_in(&line, FONT, theme.text, room, align);

        let y = rows.pills;
        match latest.thermals.as_ref().filter(|thermals| thermals.sample_count > 0) {
            Some(thermals) => {
                let mut x = PAD;
                if thermals.peak_cpu_temp_c > 0.0 {
                    let precise = |celsius| unit.precise(celsius, &texts.culture);
                    let values = [precise(thermals.peak_cpu_temp_c), precise(thermals.avg_cpu_temp_c)];
                    let text = texts.format("Bench_PeakAvg", &[&values[0], &values[1]]);
                    x = self.pill(c, (&text, theme.warning, false), From::Start, x, y, area) + 8.0;
                }
                if thermals.peak_cpu_power_w > 0.0 {
                    self.pill(c, (&thermals.peak_power(texts), theme.accent, false), From::Start, x, y, area);
                }
            }
            None => {
                let about = texts.format("Bench_Headline", &[&number]);
                self.text(c, (&about, SMALL, theme.dim_text), From::Start, PAD, y + 3.0, area);
            }
        }
        self.text(c, (&time_text(score, texts), SMALL, theme.dim_text), From::End, PAD, y + 3.0, area);
    }

    fn draw_history(&self, c: &Canvas, area: Rect) {
        const PAD: f32 = 12.0;
        let (theme, texts) = (self.look.theme(), &self.look.texts);
        let runs = Rc::clone(&self.runs.borrow());
        let unit = self.settings.borrow().unit();
        self.draw_card(c, area, false);
        let middle = |height: f32| (height - c.measure("X", SMALL).1) / 2.0;
        let dim = |text: &str, from, x, y| self.text(c, (text, SMALL, theme.dim_text), from, x, y, area);
        if runs.is_empty() {
            return dim(texts.get("Bench_HistoryEmpty"), From::Start, 14.0, middle(area.h));
        }
        let best = best(&runs);
        let line = theme.border.with_alpha(if theme.is_dark { 28 } else { 22 });
        for (i, run) in runs.iter().take(ROWS).enumerate() {
            let top = 6.0 + i as f32 * self.rows.history;
            let y = top + middle(self.rows.history);
            if i > 0 {
                c.fill(Rect::new(PAD, top, area.w - 2.0 * PAD, c.pixel()), 0.0, line);
            }
            let is_best = best.is_some_and(|best| std::ptr::eq(best, run));
            let (sign, font, color) = if is_best { ("★", BADGE, theme.accent) } else { ("", SMALL, theme.text) };
            self.text(c, (sign, BADGE, theme.accent), From::Start, PAD, y, area);
            let score = format!("{} Apollo", run.result.text(texts));
            self.text(c, (&score, font, color), From::Start, PAD + 14.0, y, area);

            let measured = run.thermals.as_ref().filter(|thermals| thermals.peak_cpu_temp_c > 0.0);
            let details = match measured {
                Some(thermals) => {
                    let peak = unit.precise(thermals.peak_cpu_temp_c, &texts.culture);
                    let watts = thermals.peak_cpu_power_w;
                    let watts = (watts > 0.0).then(|| format!(" · {} W", texts.culture.custom(watts, 1, 1)));
                    peak + &watts.unwrap_or_default()
                }
                None => format!("{} · {}", self.seconds(&run.result), self.millions(run.result.samples)),
            };
            dim(&details, From::Start, area.w * 0.42, y);
            dim(&time_text(&run.result, texts), From::End, PAD, y);
        }
    }

    fn seconds(&self, score: &Score) -> String {
        format!("{}s", self.look.texts.culture.custom(score.duration_secs, 1, 1))
    }

    fn millions(&self, samples: i64) -> String {
        format!("{}M", self.look.texts.culture.custom(samples as f64 / 1e6, 1, 1))
    }

    fn samples(&self, score: &Score) -> String {
        let texts = &self.look.texts;
        let is_large = score.samples >= 1_000_000;
        let number = if is_large { self.millions(score.samples) } else { texts.culture.grouped(score.samples) };
        texts.format("Bench_Samples", &[&number])
    }
}
