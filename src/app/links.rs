//! The links on the pages: followed with a press, told by the pointer resting on them.

use super::*;
use crate::links::Goal;

/// A longer address is cut where it is told.
const LONGEST: usize = 160;

impl Velina {
    /// The links of a page, over its picture.
    pub(super) fn links(&self, page: usize, scale: f32, cx: &Context<Self>) -> Vec<AnyElement> {
        let State::Open(doc) = &self.state else {
            return Vec::new();
        };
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
