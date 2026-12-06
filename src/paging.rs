//! Shared page-number paging for list endpoints.
//!
//! A request opts in with `per_page` (1..=200) and optionally `page` (1-based). The response is then
//! `{ items, total, page, per_page, pages }`. Without `per_page` an endpoint keeps its older shape (a bare array),
//! so existing API clients are unaffected.
use serde_json::{Value, json};

pub const MAX_PER_PAGE: i64 = 200;

#[derive(Clone, Copy)]
pub struct Paging {
    pub page: i64,
    pub per_page: i64,
}

impl Paging {
    /// From the raw `page` and `per_page` query values; `None` (legacy bare-array response) unless `per_page` is given.
    pub fn new(page: Option<i64>, per_page: Option<i64>) -> Option<Paging> {
        Some(Paging {
            page: page.unwrap_or(1).max(1),
            per_page: per_page?.clamp(1, MAX_PER_PAGE),
        })
    }
}

impl Paging {
    pub fn offset(&self) -> i64 {
        (self.page - 1) * self.per_page
    }
    /// The envelope for one page of `items` out of `total` matches.
    pub fn envelope(&self, items: Vec<Value>, total: i64) -> Value {
        json!({ "items": items, "total": total, "page": self.page, "per_page": self.per_page, "pages": (total + self.per_page - 1) / self.per_page })
    }
    /// Slices an already-filtered list (for endpoints whose permission filter runs in Rust, not SQL).
    pub fn slice(&self, all: Vec<Value>) -> Value {
        let total = all.len() as i64;
        let items = all
            .into_iter()
            .skip(self.offset() as usize)
            .take(self.per_page as usize)
            .collect();
        self.envelope(items, total)
    }
}

/// `%text%` for a case-insensitive LIKE ... ESCAPE '\' where `%`, `_` and `\` in the text match literally.
pub fn like(text: &str) -> String {
    let t = text
        .trim()
        .to_lowercase()
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{t}%")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paging_is_opt_in_and_clamped() {
        assert!(Paging::new(Some(2), None).is_none());
        let p = Paging::new(Some(0), Some(10_000)).unwrap();
        assert_eq!((p.page, p.per_page, p.offset()), (1, MAX_PER_PAGE, 0));
        assert_eq!(Paging::new(Some(3), Some(25)).unwrap().offset(), 50);
    }

    #[test]
    fn envelope_and_slice_report_totals() {
        let p = Paging::new(Some(2), Some(2)).unwrap();
        let v = p.slice((1..=5).map(|n| json!(n)).collect());
        assert_eq!(
            (v["total"].as_i64(), v["pages"].as_i64()),
            (Some(5), Some(3))
        );
        assert_eq!(v["items"], json!([3, 4]));
    }

    #[test]
    fn like_matches_wildcards_literally() {
        assert_eq!(like("  A_b%c\\ "), "%a\\_b\\%c\\\\%");
    }
}
