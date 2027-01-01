//! The links of a PDF: where they are on the pages, and where they go.

use crate::outline;
use pdfcraft_render::{DocInfo, LinkTarget};

#[derive(Clone, Debug, PartialEq)]
pub enum Goal {
    /// A page of this document, and how far down it, from 0 to 1.
    Page(usize, f32),
    /// An address, for the browser or for the mail.
    Web(String),
}

#[derive(Debug)]
pub struct Link {
    pub page: usize,
    /// Left, top, right and bottom, in points from the top left corner of the page. More than one where the link goes
    /// over more lines.
    pub parts: Vec<[f32; 4]>,
    pub goal: Goal,
}

/// In the order of the pages. Those that would run something, or open a file of the computer, are left out.
pub fn read(info: &DocInfo) -> Vec<Link> {
    let mut out: Vec<Link> = info
        .links
        .iter()
        .filter_map(|link| {
            let seen = info.pages.get(link.page)?;
            let last = info.pages.len().checked_sub(1)?;
            let goal = match &link.target {
                LinkTarget::Page(page, view) => {
                    let (page, down) = outline::place(*page, view, &info.pages)?;
                    Goal::Page(page, down)
                }
                LinkTarget::Uri(address) => Goal::Web(web(address)?),
                LinkTarget::Named(name) => Goal::Page(
                    match name.as_str() {
                        "NextPage" => (link.page + 1).min(last),
                        "PrevPage" => link.page.saturating_sub(1),
                        "FirstPage" => 0,
                        "LastPage" => last,
                        _ => return None,
                    },
                    0.0,
                ),
                _ => return None,
            };
            let part = |points: &[f32]| {
                let mut rect = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                for &[x, y] in points.as_chunks::<2>().0 {
                    let [x, y] = seen.user_to_view(x, y);
                    rect = [rect[0].min(x), rect[1].min(y), rect[2].max(x), rect[3].max(y)];
                }
                rect
            };
            let parts = if link.quads.is_empty() {
                vec![part(&link.rect)]
            } else {
                link.quads.iter().map(|quad| part(quad)).collect()
            };
            Some(Link {
                page: link.page,
                parts,
                goal,
            })
        })
        .collect();
    out.sort_by_key(|link| link.page);
    out
}

/// An address fit to be opened: of the web or of the mail, and nothing hidden in it.
pub fn web(address: &str) -> Option<String> {
    let address = address.trim();
    if address.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let small = address.to_ascii_lowercase();
    if small.starts_with("www.") {
        return Some(format!("https://{address}"));
    }
    ["https://", "http://", "mailto:"]
        .iter()
        .any(|start| small.strip_prefix(start).is_some_and(|rest| !rest.is_empty()))
        .then(|| address.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn links_go_where_they_say_and_never_to_a_file() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/links.pdf");
        let bytes = Arc::new(std::fs::read(path).expect("it is there"));
        let links = read(&pdfcraft_render::inspect(bytes, None).expect("it is a PDF"));
        let goals: Vec<_> = links.iter().map(|link| link.goal.clone()).collect();
        assert_eq!(goals.len(), 4);
        assert!(
            matches!(goals[0], Goal::Page(2, down) if (down - 0.5).abs() < 0.02),
            "{:?}",
            goals[0]
        );
        assert_eq!(goals[1], Goal::Web("https://example.org/article?a=1".into()));
        assert_eq!(goals[2], Goal::Web("https://www.example.org".into()));
        assert_eq!(goals[3], Goal::Page(1, 0.0));
        let [x0, y0, x1, y1] = links[0].parts[0].map(f32::round);
        assert_eq!([x0, y0, x1, y1], [60.0, 87.0, 260.0, 107.0]);
    }

    #[test]
    fn only_the_web_and_the_mail_are_opened() {
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://",
            "https://a b",
            "java\nscript:x",
            "/etc",
        ] {
            assert_eq!(web(bad), None, "{bad}");
        }
        assert_eq!(web(" MAILTO:me@example.org "), Some("MAILTO:me@example.org".into()));
    }
}
