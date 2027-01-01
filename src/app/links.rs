//! The links on the pages: followed with a press, told by the pointer resting on them.

use super::*;
use crate::links::Goal;

/// A longer address is cut where it is told.
const LONGEST: usize = 160;

/// The link the keyboard is on.
pub struct Linking {
    /// The Tab key comes to the links through it.
    pub focus: FocusHandle,
    at: Option<usize>,
    /// The link the Tab key would start from.
    entry: Option<usize>,
}

impl Linking {
    pub fn new(cx: &mut Context<Velina>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            at: None,
            entry: None,
        }
    }
}

impl Velina {
    /// The first link in sight is where the Tab key goes, and one out of sight does not keep the keyboard.
    pub(super) fn follow_links(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let State::Open(doc) = &self.state else {
            return;
        };
        let here = self.page_seen();
        let first = doc.links.partition_point(|link| link.page < here);
        self.linking.entry = Some(first).filter(|&ix| ix < doc.links.len());
        let Some(at) = self.linking.at else {
            return;
        };
        let focused = self.linking.focus.is_focused(window);
        let gone = doc
            .links
            .get(at)
            .is_none_or(|link| !self.in_view(self.rows.of(link.page)));
        if gone || !focused {
            self.linking.at = None;
            if focused {
                self.focus.focus(window, cx);
            }
        }
    }

    /// The Tab key came to the links.
    pub(super) fn enter_links(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.linking.at.is_none()
            && let Some(ix) = self.linking.entry
        {
            self.go_to_link(ix, cx);
        }
    }

    fn go_to_link(&mut self, ix: usize, cx: &mut Context<Self>) {
        let State::Open(doc) = &self.state else {
            return;
        };
        let Some((page, Some(&rect))) = doc.links.get(ix).map(|link| (link.page, link.parts.first())) else {
            return;
        };
        self.linking.at = Some(ix);
        self.show(page, rect);
        cx.notify();
    }

    pub(super) fn step_link(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(at), State::Open(doc)) = (self.linking.at, &self.state) else {
            return;
        };
        let to = if forward {
            Some(at + 1).filter(|&ix| ix < doc.links.len())
        } else {
            at.checked_sub(1)
        };
        match to {
            Some(ix) => self.go_to_link(ix, cx),
            None => self.leave_links(window, cx),
        }
    }

    fn leave_links(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.linking.at = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Escape on a link: whether there was one.
    pub(super) fn dismiss_link(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let here = self.linking.focus.is_focused(window);
        if here {
            self.leave_links(window, cx);
        }
        here
    }

    pub(super) fn press_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(at), State::Open(doc)) = (self.linking.at, &self.state) else {
            return;
        };
        let Some(goal) = doc.links.get(at).map(|link| link.goal.clone()) else {
            return;
        };
        self.unselect();
        if matches!(goal, Goal::Page(..)) {
            self.leave_links(window, cx);
        }
        self.follow_link(&goal, cx);
    }

    /// The links of a page, over its picture.
    pub(super) fn links(&self, page: usize, scale: f32, window: &Window, cx: &Context<Self>) -> Vec<AnyElement> {
        let State::Open(doc) = &self.state else {
            return Vec::new();
        };
        // Under a tool, a page is only paper.
        if self.noting.tool().is_some() {
            return Vec::new();
        }
        let p = pal(cx);
        let first = doc.links.partition_point(|link| link.page < page);
        let here = doc.links[first..].iter().take_while(|link| link.page == page);
        let mut out = Vec::new();
        for (ix, link) in here.enumerate() {
            let name: SharedString = match &link.goal {
                Goal::Page(to, _) => format!("{} {}", self.words.page_name, to + 1).into(),
                Goal::Web(address) if address.chars().count() > LONGEST => {
                    address.chars().take(LONGEST).chain(['…']).collect::<String>().into()
                }
                Goal::Web(address) => address.clone().into(),
            };
            let all = first + ix;
            let stop = self.linking.at.or(self.linking.entry) == Some(all);
            let ring = self.linking.at == Some(all) && self.linking.focus.is_focused(window);
            for (part, rect) in link.parts.iter().enumerate() {
                let [x0, y0, x1, y1] = doc.seen(page, *rect).map(|v| px(v * scale));
                let (app, goal) = (cx.entity().downgrade(), link.goal.clone());
                out.push(
                    div()
                        .id(SharedString::from(format!("link-{page}-{ix}-{part}")))
                        .role(Role::Link)
                        .aria_label(name.clone())
                        .absolute()
                        .left(x0)
                        .top(y0)
                        .w(x1 - x0)
                        .h(y1 - y0)
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.accent.opacity(0.12)))
                        .when(ring, |s| {
                            s.border_2()
                                .rounded(px(2.0))
                                .border_color(look::on_page(self.toned, cx))
                        })
                        .when(stop && part == 0, |s| {
                            s.track_focus(&self.linking.focus).key_context("Link")
                        })
                        .tooltip(look::tip(name.clone()))
                        .on_click(move |_, _, cx| {
                            // Nothing to do if the window is already gone.
                            let _ = app.update(cx, |app, cx| app.follow_link(&goal, cx));
                        })
                        .into_any_element(),
                );
            }
        }
        out
    }

    fn follow_link(&mut self, goal: &Goal, cx: &mut Context<Self>) {
        // The mouse was selecting the text of the link.
        if self.selecting() {
            return;
        }
        match goal {
            Goal::Page(page, down) => {
                let State::Open(doc) = &self.state else {
                    return;
                };
                // How far down a page something was says nothing once the page is turned.
                let down = if doc.turn() == Turn::default() { *down } else { 0.0 };
                self.leave();
                self.jump_into(*page, down, cx);
            }
            Goal::Web(address) => cx.open_url(address),
        }
    }
}
