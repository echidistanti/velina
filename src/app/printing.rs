//! The panel for printing: the sheet as it will come out on the left, and what to choose on the right.

use super::forms::with_extension;
use super::*;
use crate::draft::{beside, same};
use crate::look::{control, icon};
use crate::memory::Printed;
use crate::press::{self, Errand, Press, Preview, Printer, Skills};
use crate::sheets::{self, Arrange, Order, Sheet, Wrong};
use gpui_kit::component::FocusTrapElement as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::{FontWeight, Toggled};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;

/// The room for the sheet, and how wide what is to be chosen is.
const SHEET: (f32, f32) = (320.0, 420.0);
const CHOICES: f32 = 340.0;
const TALL: f32 = 570.0;
/// More copies than this are most likely a slip of the finger.
const MOST: u32 = 999;

/// Every sheet asked for has a number of its own, so that late answers are known.
static ASKED: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, PartialEq)]
enum Which {
    All,
    Here,
    Some,
}

pub struct Printing {
    press: Press,
    title: String,
    /// The page one was reading.
    here: usize,
    comic: bool,
    noted: bool,
    focus: FocusHandle,
    go: FocusHandle,
    /// None until the system has told.
    printers: Option<Vec<Printer>>,
    printer: usize,
    /// To a file, and not to a printer.
    pdf: bool,
    /// Whether it may go to a file, and whether it takes a password now.
    flat: bool,
    locked: bool,
    skills: Skills,
    paper: usize,
    which: Which,
    range: Entity<InputState>,
    copies: Entity<InputState>,
    arrange: Arrange,
    actual: bool,
    notes: bool,
    kept: Printed,
    more: bool,
    order: Order,
    sheets: Vec<Sheet>,
    wrong: Option<Wrong>,
    /// The side that is shown.
    side: usize,
    show: mpsc::Sender<Preview>,
    /// What was last asked for, and its number.
    asked: Option<(Sheet, bool, bool, u32)>,
    number: u64,
    picture: Option<Arc<RenderImage>>,
    sending: bool,
    failed: Option<SharedString>,
    _heard: Vec<Subscription>,
}

impl Printing {
    fn two_sided(&self) -> bool {
        self.arrange == Arrange::Booklet || (self.kept.two_sided && self.skills.two_sided)
    }

    fn copies(&self, cx: &App) -> u32 {
        self.copies.read(cx).value().trim().parse().unwrap_or(1).clamp(1, MOST)
    }

    fn ready(&self) -> bool {
        let somewhere = self.pdf || self.printers.as_ref().is_some_and(|all| !all.is_empty());
        !self.sending && !self.sheets.is_empty() && somewhere
    }

    fn grey(&self) -> bool {
        self.kept.grey && !self.pdf
    }
}

impl Velina {
    pub(super) fn open_print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.printing.is_some() || self.presenting.is_some() || !self.leave_field(window, cx) {
            return;
        }
        let (here, noted) = (self.page_seen(), self.has_notes());
        let State::Open(doc) = &self.state else {
            return;
        };
        if !doc.printable() {
            self.tell(self.words.print_forbidden, cx);
            return;
        }
        let comic = !doc.has_text();
        let (flat, locked) = (doc.flattenable(), doc.locked());
        let press = doc.press();
        let (show, drawn) = press.previews();
        cx.spawn(async move |this, cx| {
            while let Ok((number, picture)) = drawn.recv().await {
                let going = this.update(cx, |app, cx| {
                    if let Some(printing) = app.printing.as_mut().filter(|printing| printing.number == number) {
                        if let Some(old) = printing.picture.replace(picture) {
                            cx.drop_image(old, None);
                        }
                        cx.notify();
                    }
                });
                if going.is_err() {
                    return;
                }
            }
        })
        .detach();
        let digits = |typed: &str| typed.chars().all(|c| c.is_ascii_digit());
        let copies = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("1")
                .validate(move |typed, _| digits(typed))
        });
        let range = cx.new(|cx| InputState::new(window, cx).placeholder(self.words.range_hint));
        let hear =
            |app: &mut Self, _: &Entity<InputState>, e: &InputEvent, window: &mut Window, cx: &mut Context<Self>| {
                match e {
                    InputEvent::Change => app.lay_sheets(cx),
                    InputEvent::PressEnter { .. } => app.print(window, cx),
                    _ => {}
                }
            };
        let heard = vec![
            cx.subscribe_in(&copies, window, hear),
            cx.subscribe_in(&range, window, hear),
        ];
        // Until the printer is known, whatever there is.
        let skills = Skills::any();
        let kept = cx.global::<Settings>().print.clone();
        let paper = skills.paper(kept.paper.as_deref());
        let order = Order {
            pages: Vec::new(),
            paper: skills.papers[paper].size,
            arrange: Arrange::One,
            actual: false,
            notes: true,
            whole: false,
        };
        let printing = Printing {
            press,
            title: self
                .name
                .as_ref()
                .map_or_else(|| "Velina".into(), |name| name.to_string()),
            here,
            comic,
            noted,
            focus: cx.focus_handle(),
            go: cx.focus_handle(),
            printers: None,
            printer: 0,
            pdf: false,
            flat,
            locked,
            skills,
            paper,
            which: Which::All,
            range,
            copies,
            arrange: Arrange::One,
            actual: false,
            notes: true,
            kept,
            more: false,
            order,
            sheets: Vec::new(),
            wrong: None,
            side: 0,
            show,
            asked: None,
            number: 0,
            picture: None,
            sending: false,
            failed: None,
            _heard: heard,
        };
        printing.go.focus(window, cx);
        self.printing = Some(Box::new(printing));
        self.lay_sheets(cx);
        let looking = cx.background_executor().spawn(async { press::printers() });
        cx.spawn(async move |this, cx| {
            let (all, usual) = looking.await;
            // The window may be gone, or the panel closed.
            let _ = this.update(cx, |app, cx| {
                let Some(printing) = &mut app.printing else {
                    return;
                };
                let last = printing.kept.printer.as_ref();
                let at = last.and_then(|last| all.iter().position(|printer| printer.id == *last));
                // With no printer, a file is where it can go.
                printing.pdf |= all.is_empty() && printing.flat;
                printing.printers = Some(all);
                if printing.pdf {
                    app.lay_sheets(cx);
                    return;
                }
                app.take_printer(at.unwrap_or(usual), cx);
            });
        })
        .detach();
    }

    /// Chooses a printer, and asks what it can do.
    fn take_printer(&mut self, at: usize, cx: &mut Context<Self>) {
        cx.notify();
        let Some(printing) = &mut self.printing else {
            return;
        };
        printing.printer = at;
        let Some(printer) = printing.printers.as_ref().and_then(|all| all.get(at)) else {
            return;
        };
        let id = printer.id.clone();
        let asked = cx.background_executor().spawn(async move { (press::skills(&id), id) });
        cx.spawn(async move |this, cx| {
            let (skills, id) = asked.await;
            let _ = this.update(cx, |app, cx| {
                let Some(printing) = &mut app.printing else {
                    return;
                };
                let now = printing.printers.as_ref().and_then(|all| all.get(printing.printer));
                if now.is_some_and(|now| now.id == id) {
                    printing.paper = skills.paper(printing.kept.paper.as_deref());
                    printing.skills = skills;
                    app.lay_sheets(cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn close_print(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(printing) = self.printing.take() else {
            return false;
        };
        if let Some(picture) = printing.picture {
            cx.drop_image(picture, Some(window));
        }
        self.focus.focus(window, cx);
        cx.notify();
        true
    }

    /// Works out the sheets again, after any choice.
    pub(super) fn lay_sheets(&mut self, cx: &mut Context<Self>) {
        let (State::Open(doc), Some(printing)) = (&self.state, &mut self.printing) else {
            return;
        };
        let count = doc.pages.len();
        let pages = match printing.which {
            Which::All => Ok((0..count).collect()),
            Which::Here => Ok(vec![printing.here]),
            Which::Some => sheets::range(&printing.range.read(cx).value(), count),
        };
        printing.wrong = pages.as_ref().err().copied();
        let paper = printing.skills.papers.get(printing.paper);
        printing.order = Order {
            pages: pages.unwrap_or_default(),
            paper: paper.map_or(printing.order.paper, |paper| paper.size),
            arrange: printing.arrange,
            actual: printing.actual,
            notes: printing.notes,
            whole: printing.pdf,
        };
        printing.sheets = printing.order.sheets(&doc.pages);
        printing.side = printing.side.min(printing.sheets.len().saturating_sub(1));
        cx.notify();
    }

    /// Changes one of the choices.
    fn choose_print(&mut self, change: impl FnOnce(&mut Printing), cx: &mut Context<Self>) {
        if let Some(printing) = &mut self.printing {
            change(printing);
            self.lay_sheets(cx);
        }
    }

    fn step_copies(&mut self, more: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(printing) = &self.printing else {
            return;
        };
        let now = printing.copies(cx);
        let next = if more { now + 1 } else { now - 1 }.clamp(1, MOST);
        let field = printing.copies.clone();
        field.update(cx, |field, cx| field.set_value(next.to_string(), window, cx));
        cx.notify();
    }

    fn print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.printing.as_ref().is_some_and(|printing| printing.pdf) {
            self.save_pdf(window, cx);
            return;
        }
        let Some(printing) = self.printing.as_mut().filter(|printing| printing.ready()) else {
            return;
        };
        let printer = printing.printers.as_ref().and_then(|all| all.get(printing.printer));
        let (Some(printer), Some(paper)) = (printer.cloned(), printing.skills.papers.get(printing.paper)) else {
            return;
        };
        let errand = Errand {
            printer: printer.id.clone(),
            paper: paper.name.clone(),
            copies: printing.copies(cx),
            two_sided: printing.two_sided(),
            grey: printing.kept.grey,
            title: printing.title.clone(),
            order: printing.order.clone(),
        };
        let kept = Printed {
            printer: Some(printer.id),
            paper: Some(errand.paper.clone()),
            ..printing.kept.clone()
        };
        (printing.sending, printing.failed) = (true, None);
        let press = printing.press.clone();
        menu::set(|settings| settings.print = kept, cx);
        let sending = cx.background_executor().spawn(async move { press.send(&errand) });
        cx.spawn_in(window, async move |this, cx| {
            let sent = sending.await;
            // With the window gone there is nobody to tell.
            let _ = this.update_in(cx, |app, window, cx| match sent {
                Ok(()) => {
                    app.close_print(window, cx);
                    app.tell(app.words.print_sent.replace('#', &printer.name), cx);
                }
                Err(why) => {
                    let why: SharedString = app.words.print_failed.replace('#', &why).into();
                    match &mut app.printing {
                        Some(printing) => (printing.sending, printing.failed) = (false, Some(why)),
                        None => app.tell(why, cx),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Asks where, and writes the sheets there as a file. One stays on the document.
    fn save_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(path), Some(printing)) = (self.path.clone(), &mut self.printing) else {
            return;
        };
        if !printing.ready() {
            return;
        }
        let beside = beside(&path, self.words.flat, "pdf");
        let folder = beside.parent().unwrap_or(Path::new("/")).to_owned();
        let name = beside.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let picked = cx.prompt_for_new_path(&folder, Some(&name));
        (printing.sending, printing.failed) = (true, None);
        let (press, order) = (printing.press.clone(), printing.order.clone());
        cx.spawn_in(window, async move |this, cx| {
            let to = match picked.await {
                Ok(Ok(to)) => to.map(with_extension),
                // A desktop without file dialogs: next to the file it comes from, under a name nobody has.
                _ => Some(beside),
            };
            // Not over the file it comes from.
            let to = this.update(cx, |app, cx| {
                let copy = match &app.state {
                    State::Open(doc) => doc.copy(),
                    _ => None,
                };
                let original = to
                    .as_ref()
                    .is_some_and(|to| same(to, &path) || copy.is_some_and(|copy| copy.is_original(to)));
                if let Some(printing) = app.printing.as_mut().filter(|_| original || to.is_none()) {
                    printing.sending = false;
                    printing.failed = original.then(|| app.words.form_original.into());
                    cx.notify();
                }
                to.filter(|_| !original)
            });
            let Ok(Some(to)) = to else {
                return;
            };
            let file = to.clone();
            let saved = cx
                .background_executor()
                .spawn(async move { press.save(&order, &file) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| match saved {
                Ok(()) => {
                    app.close_print(window, cx);
                    let name = to.file_name().unwrap_or_default().to_string_lossy();
                    app.tell(app.words.form_saved.replace('#', &name), cx);
                }
                Err(why) => {
                    let why: SharedString = app.words.form_not_saved.replace('#', &why).into();
                    match &mut app.printing {
                        Some(printing) => (printing.sending, printing.failed) = (false, Some(why)),
                        None => app.tell(why, cx),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn print_card(&mut self, p: Pal, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.printing.as_ref()?;
        let w = self.words;
        // As if the text of the window were at its own size.
        let by = 16.0 / f32::from(window.rem_size());
        let room = window.viewport_size().map(|side| (f32::from(side) - look::SHADOW) * by);
        let seen = room.width >= SHEET.0 + CHOICES + 110.0;
        let tall = (room.height - 190.0).clamp(150.0, SHEET.1);
        let sheet = seen.then(|| self.sheet_shown(tall, p, window, cx));
        let choices = self.print_choices(p, cx);
        let printing = self.printing.as_ref()?;
        let app = cx.entity().downgrade();
        let cancel = control("print-cancel", Role::Button, w.cancel, true, p)
            .h(u(34.0))
            .px(u(16.0))
            .flex()
            .items_center()
            .rounded_full()
            .border_1()
            .border_color(p.edge)
            .hover(move |s| s.bg(p.hover))
            .child(text(w.cancel, 14.0, p.text));
        let cancel = press(cancel, true, None, move |_, window, cx| {
            let _ = app.update(cx, |app, cx| app.close_print(window, cx));
        });
        let app = cx.entity().downgrade();
        let name = match (printing.pdf, printing.sending) {
            (true, _) => w.save_pdf_now,
            (false, true) => w.print_sending,
            (false, false) => w.print_now,
        };
        // It has the keyboard from the start, also while there is no printer yet.
        let go = control("print-go", Role::Button, name, true, p)
            .track_focus(&printing.go)
            .h(u(34.0))
            .px(u(20.0))
            .flex()
            .items_center()
            .rounded_full()
            .bg(p.fill)
            .when(!printing.ready(), |s| s.opacity(0.45))
            .hover(move |s| s.bg(p.fill_hover))
            .child(text(name, 14.0, gpui_kit::white()));
        let go = press(go, true, None, move |_, window, cx| {
            let _ = app.update(cx, |app, cx| app.print(window, cx));
        });
        let sides = printing.sheets.len();
        let used = if printing.two_sided() { sides.div_ceil(2) } else { sides };
        let used = used * printing.copies(cx) as usize;
        let used = match printing.pdf {
            true => w.pages_made.replace('#', &sides.to_string()),
            false => w.sheets.replace('#', &used.to_string()),
        };
        let foot = h_flex()
            .w_full()
            .pt(u(12.0))
            .gap(u(8.0))
            .child(text(used, 13.0, p.muted).flex_1())
            .child(cancel)
            .child(go);
        let right = v_flex()
            .w(u(CHOICES))
            .min_h_0()
            .flex_shrink_0()
            .child(
                text(w.print_now, 16.0, p.text)
                    .font_weight(FontWeight::SEMIBOLD)
                    .pb(u(10.0)),
            )
            .child(
                v_flex()
                    .id("print-choices")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    // The mark of what the keyboard is on goes a little out of it.
                    .px(u(3.0))
                    .mx(u(-3.0))
                    .gap(u(10.0))
                    .children(choices),
            )
            .children(printing.failed.clone().map(|why| text(why, 13.0, p.warn).pt(u(10.0))))
            .child(foot);
        let card = h_flex()
            .id("print-card")
            .role(Role::Dialog)
            .aria_label(w.print_now)
            .key_context("Printing")
            // Always as high, whatever is open in it.
            .h(u((room.height - 24.0).min(TALL)))
            .items_stretch()
            .p(u(20.0))
            .gap(u(20.0))
            .rounded(u(14.0))
            .bg(p.panel)
            .border_1()
            .border_color(p.line)
            .shadow_lg()
            .children(sheet)
            .child(right)
            .focus_trap("print", &printing.focus);
        let veil = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .bg(gpui_kit::black().opacity(0.35))
            .flex()
            .items_center()
            .justify_center();
        Some(veil.child(card).into_any_element())
    }

    /// The side of the sheet as it will be, and the way to the others.
    fn sheet_shown(&mut self, tall: f32, p: Pal, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let w = self.words;
        let Some(printing) = &mut self.printing else {
            return div().into_any_element();
        };
        let sheet = printing.sheets.get(printing.side);
        let (sw, sh) = sheet.map_or(printing.order.paper, |sheet| sheet.size);
        let by = (SHEET.0 / sw as f32).min(tall / sh as f32);
        let (wide, high) = (sw as f32 * by, sh as f32 * by);
        if let Some(sheet) = sheet {
            let pixels = (wide / 16.0 * f32::from(window.rem_size()) * window.scale_factor()).round() as u32;
            let wanted = (sheet.clone(), printing.notes, printing.grey(), pixels);
            if printing.asked.as_ref() != Some(&wanted) {
                printing.number = ASKED.fetch_add(1, Ordering::Relaxed);
                // With its thread gone, the sheet stays white.
                let _ = printing.show.send(Preview {
                    sheet: wanted.0.clone(),
                    notes: wanted.1,
                    grey: wanted.2,
                    width: wanted.3,
                    number: printing.number,
                });
                printing.asked = Some(wanted);
            }
        }
        let picture = printing.picture.clone().filter(|_| sheet.is_some());
        let paper = div()
            .w(u(wide))
            .h(u(high))
            .flex_shrink_0()
            .overflow_hidden()
            .bg(gpui_kit::white())
            .map(|s| if sheet.is_some() { s.shadow_md() } else { s.opacity(0.4) })
            .children(picture.map(|picture| img(picture).size_full()));
        let (side, sides) = (printing.side, printing.sheets.len());
        let step =
            |id: &'static str, image: &'static str, name: &'static str, to: Option<usize>, cx: &mut Context<Self>| {
                let app = cx.entity().downgrade();
                let el = control(id, Role::Button, name, to.is_some(), p)
                    .size(u(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(u(6.0))
                    .hover(move |s| s.bg(p.hover))
                    .child(icon(image, 18.0, p.text));
                press(el, to.is_some(), Some(name.into()), move |_, _, cx| {
                    let _ = app.update(cx, |app, cx| {
                        if let (Some(printing), Some(to)) = (&mut app.printing, to) {
                            printing.side = to;
                            cx.notify();
                        }
                    });
                })
            };
        let back = step("side-previous", "previous", w.side_previous, side.checked_sub(1), cx);
        let on = Some(side + 1).filter(|&next| next < sides);
        let on = step("side-next", "next", w.side_next, on, cx);
        v_flex()
            .w(u(SHEET.0))
            .flex_shrink_0()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_h(u(tall))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(paper),
            )
            .child(h_flex().pt(u(12.0)).h(u(46.0)).gap(u(8.0)).when(sides > 1, |s| {
                s.child(back)
                    .child(text(format!("{} / {sides}", side + 1), 13.0, p.muted))
                    .child(on)
            }))
            .into_any_element()
    }

    fn print_choices(&self, p: Pal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(printing) = &self.printing else {
            return Vec::new();
        };
        let w = self.words;
        let line = |name: &'static str, choice: AnyElement| {
            h_flex()
                .w_full()
                .min_h(u(30.0))
                .flex_shrink_0()
                .gap(u(8.0))
                .child(text(name, 13.0, p.muted).w(u(92.0)).flex_shrink_0())
                .child(div().flex_1().min_w_0().child(choice))
                .into_any_element()
        };
        let aside = |words: SharedString, ink| text(words, 12.5, ink).pl(u(100.0)).into_any_element();
        let mut out = Vec::new();
        let all = printing.printers.as_deref().unwrap_or_default();
        match &printing.printers {
            None if !printing.pdf => {
                out.push(line(w.printer, text(w.printer_wait, 13.0, p.muted).into_any_element()));
            }
            Some(all) if all.is_empty() && !printing.flat => {
                out.push(line(w.printer, text(w.printer_none, 13.0, p.warn).into_any_element()));
                out.push(aside(w.printer_none_more.into(), p.muted));
            }
            _ => {
                let mut names: Vec<SharedString> = all.iter().map(|printer| printer.name.clone().into()).collect();
                let file = names.len();
                if printing.flat {
                    names.push(w.save_pdf.into());
                }
                let at = if printing.pdf { file } else { printing.printer };
                let act = move |app: &mut Self, at, cx: &mut Context<Self>| {
                    let Some(printing) = &mut app.printing else {
                        return;
                    };
                    printing.pdf = at == file;
                    printing.failed = None;
                    if !printing.pdf {
                        app.take_printer(at, cx);
                    }
                    app.lay_sheets(cx);
                };
                out.push(line(
                    w.printer,
                    self.drop_down("printer", w.printer, names, at, p, cx, act),
                ));
            }
        }
        if !printing.flat {
            out.push(aside(w.save_pdf_forbidden.into(), p.muted));
        } else if printing.pdf && printing.locked {
            out.push(aside(w.save_pdf_unlocked.into(), p.warn));
        }
        if !printing.pdf {
            out.push(line(w.copies, self.copies_row(printing, p, cx)));
        }
        let which = [Which::All, Which::Here, Which::Some];
        let pages = [w.pages_all, w.pages_here, w.pages_some];
        let at = which.iter().position(|which| *which == printing.which);
        out.push(line(
            w.print_pages,
            segments("pages", &pages, at, p, cx, move |app, ix, window, cx| {
                app.choose_print(|printing| printing.which = which[ix], cx);
                if let Some(printing) = app.printing.as_ref().filter(|_| which[ix] == Which::Some) {
                    printing.range.clone().update(cx, |range, cx| range.focus(window, cx));
                }
            }),
        ));
        if printing.which == Which::Some {
            out.push(line("", field(&printing.range, w.print_pages, p)));
            let State::Open(doc) = &self.state else {
                return out;
            };
            match printing.wrong {
                Some(Wrong::Beyond) => {
                    let most = doc.pages.len().to_string();
                    out.push(aside(w.range_beyond.replace('#', &most).into(), p.warn));
                }
                Some(Wrong::Unclear) => out.push(aside(w.range_unclear.into(), p.warn)),
                None => {}
            }
        }
        if !printing.pdf {
            if printing.arrange == Arrange::Booklet {
                out.push(line(w.two_sided, text(w.booklet_more, 13.0, p.text).into_any_element()));
            } else if printing.skills.two_sided {
                let on = printing.kept.two_sided;
                let act = |printing: &mut Printing, on| printing.kept.two_sided = on;
                out.push(line(w.two_sided, switch("two-sided", w.two_sided, on, cx, act)));
            }
            if !printing.skills.two_sided {
                let words = text(w.one_sided_only, 13.0, p.muted).into_any_element();
                out.push(match printing.arrange {
                    Arrange::Booklet => aside(w.one_sided_only.into(), p.warn),
                    _ => line(w.two_sided, words),
                });
            }
            let inks = [w.ink_colour, w.ink_grey];
            out.push(line(
                w.ink,
                segments(
                    "ink",
                    &inks,
                    Some(printing.kept.grey.into()),
                    p,
                    cx,
                    |app, ix, _, cx| app.choose_print(|printing| printing.kept.grey = ix == 1, cx),
                ),
            ));
        }
        if printing.noted {
            let act = |printing: &mut Printing, on| printing.notes = on;
            out.push(line(
                w.print_notes,
                switch("print-notes", w.print_notes, printing.notes, cx, act),
            ));
        }
        let app = cx.entity().downgrade();
        let open = printing.more;
        let more = control("print-more", Role::Button, w.print_more, true, p)
            .aria_expanded(open)
            .h(u(30.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(u(4.0))
            .px(u(4.0))
            .mx(u(-4.0))
            .rounded(u(6.0))
            .hover(move |s| s.bg(p.hover))
            .child(icon(if open { "down" } else { "next" }, 16.0, p.muted))
            .child(text(w.print_more, 13.0, p.text));
        out.push(press(more, true, None, move |_, _, cx| {
            let _ = app.update(cx, |app, cx| app.choose_print(|printing| printing.more = !open, cx));
        }));
        if !open {
            return out;
        }
        // A file with one page to a side has the pages as they are.
        if !printing.pdf || printing.arrange != Arrange::One {
            let papers = printing
                .skills
                .papers
                .iter()
                .map(|paper| paper.name.clone().into())
                .collect();
            let act = |app: &mut Self, at, cx: &mut Context<Self>| {
                app.choose_print(
                    |printing| {
                        printing.paper = at;
                        // The next printer is asked for the same.
                        printing.kept.paper = printing.skills.papers.get(at).map(|paper| paper.name.clone());
                    },
                    cx,
                )
            };
            out.push(line(
                w.paper,
                self.drop_down("paper", w.paper, papers, printing.paper, p, cx, act),
            ));
        }
        let at = Arrange::ALL.iter().position(|each| *each == printing.arrange);
        out.push(line(
            w.per_side,
            segments("per-side", &["1", "2", "4", w.booklet], at, p, cx, |app, ix, _, cx| {
                app.choose_print(|printing| printing.arrange = Arrange::ALL[ix], cx)
            }),
        ));
        // A scan has no size of its own.
        if printing.arrange == Arrange::One && !printing.comic && !printing.pdf {
            let sizes = [w.size_fit, w.size_actual];
            out.push(line(
                w.print_size,
                segments(
                    "print-size",
                    &sizes,
                    Some(printing.actual.into()),
                    p,
                    cx,
                    |app, ix, _, cx| app.choose_print(|printing| printing.actual = ix == 1, cx),
                ),
            ));
        }
        out
    }

    fn copies_row(&self, printing: &Printing, p: Pal, cx: &mut Context<Self>) -> AnyElement {
        let w = self.words;
        let now = printing.copies(cx);
        let step = |id: &'static str, image: &'static str, name: &'static str, more: bool, may: bool| {
            let app = cx.entity().downgrade();
            let el = control(id, Role::Button, name, may, p)
                .size(u(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(u(6.0))
                .hover(move |s| s.bg(p.hover))
                .child(icon(image, 16.0, p.text));
            press(el, may, Some(name.into()), move |_, window, cx| {
                let _ = app.update(cx, |app, cx| app.step_copies(more, window, cx));
            })
        };
        h_flex()
            .gap(u(4.0))
            .child(step("copies-less", "zoom-out", w.copies_less, false, now > 1))
            .child(div().w(u(52.0)).child(field(&printing.copies, w.copies, p)))
            .child(step("copies-more", "zoom-in", w.copies_more, true, now < MOST))
            .into_any_element()
    }

    /// A list that opens when it is pressed.
    #[allow(clippy::too_many_arguments)]
    fn drop_down(
        &self,
        id: &'static str,
        name: &'static str,
        all: Vec<SharedString>,
        at: usize,
        p: Pal,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, usize, &mut Context<Self>) + Copy + 'static,
    ) -> AnyElement {
        let app = cx.entity().downgrade();
        let now = all.get(at).cloned().unwrap_or_default();
        Button::new(id)
            .accessibility_label(format!("{name}: {now}"))
            .w_full()
            .h(u(30.0))
            .px(u(8.0))
            .child(
                h_flex()
                    .w(u(CHOICES - 118.0))
                    .justify_between()
                    .gap(u(6.0))
                    .child(
                        text(now, 13.0, p.text)
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis(),
                    )
                    .child(icon("down", 14.0, p.muted)),
            )
            .dropdown_menu(move |menu, _, _| {
                let menu = menu.scrollable(true).max_h(px(320.0));
                all.iter().enumerate().fold(menu, |menu, (ix, name)| {
                    let app = app.clone();
                    menu.item(
                        PopupMenuItem::new(name.clone())
                            .checked(ix == at)
                            .on_click(move |_, _, cx| {
                                let _ = app.update(cx, |app, cx| act(app, ix, cx));
                            }),
                    )
                })
            })
            .into_any_element()
    }
}

fn field(state: &Entity<InputState>, name: &'static str, p: Pal) -> AnyElement {
    let field = Input::new(state)
        .aria_label(name)
        .px(u(8.0))
        .py(px(0.0))
        .rounded(px(6.0))
        .bg(p.field)
        .text_size(u(13.0));
    Styled::h(field, u(30.0)).into_any_element()
}

fn switch(
    id: &'static str,
    name: &'static str,
    on: bool,
    cx: &mut Context<Velina>,
    act: impl Fn(&mut Printing, bool) + Copy + 'static,
) -> AnyElement {
    let app = cx.entity().downgrade();
    Switch::new(id)
        .accessibility_label(name)
        .checked(on)
        .on_click(move |on, _, cx| {
            let on = *on;
            let _ = app.update(cx, |app, cx| app.choose_print(|printing| act(printing, on), cx));
        })
        .into_any_element()
}

/// A few choices side by side, one of them taken.
fn segments(
    id: &'static str,
    names: &[&'static str],
    at: Option<usize>,
    p: Pal,
    cx: &mut Context<Velina>,
    act: impl Fn(&mut Velina, usize, &mut Window, &mut Context<Velina>) + Copy + 'static,
) -> AnyElement {
    let all = names.iter().enumerate().map(|(ix, &name)| {
        let app = cx.entity().downgrade();
        let on = at == Some(ix);
        let el = control((id, ix), Role::RadioButton, name, true, p)
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .h(u(28.0))
            .px(u(8.0))
            .flex_grow(1.0)
            .flex()
            .items_center()
            .justify_center()
            .rounded(u(6.0))
            .border_1()
            // Told by its shape too, not only by its colour.
            .border_color(if on { p.accent } else { gpui_kit::transparent_black() })
            .when(on, |s| s.bg(p.dim))
            .hover(move |s| s.bg(if on { p.dim } else { p.hover }))
            .child(text(name, 13.0, p.text).whitespace_nowrap());
        press(el, true, None, move |_, window, cx| {
            // Nothing to do if the window is already gone.
            let _ = app.update(cx, |app, cx| act(app, ix, window, cx));
        })
    });
    h_flex().w_full().gap(u(2.0)).children(all).into_any_element()
}
