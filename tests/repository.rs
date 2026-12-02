#![cfg(feature = "repository")]

use saola_kit::repository::{
    CursorParams, DEFAULT_CURSOR_LIMIT, MAX_PER_PAGE, PageParams, PageResult,
};

#[test]
fn page_params_clamps_and_computes_offset() {
    let clamped = PageParams::new(0, 500);
    assert_eq!(clamped.page, 1);
    assert_eq!(clamped.per_page, MAX_PER_PAGE);
    assert_eq!(clamped.offset(), 0);

    let page3 = PageParams::new(3, 15);
    assert_eq!(page3.offset(), 30);
}

#[test]
fn page_result_computes_pagination_meta() {
    let empty = PageResult::<i32>::new(vec![], 0, PageParams::new(1, 20));
    assert_eq!(empty.meta.last_page, 1);
    assert!(!empty.meta.has_more);

    let first = PageResult::new(vec![1, 2, 3], 7, PageParams::new(1, 3));
    assert_eq!(first.meta.last_page, 3);
    assert!(first.meta.has_more);

    let last = PageResult::new(vec![7], 7, PageParams::new(3, 3));
    assert!(!last.meta.has_more);
}

#[test]
fn cursor_params_defaults_and_clamps() {
    let def = CursorParams::default();
    assert_eq!(def.before, None);
    assert_eq!(def.after, None);
    assert_eq!(def.limit, DEFAULT_CURSOR_LIMIT);

    let clamped = CursorParams::new(Some(100), None, 0);
    assert_eq!(clamped.limit, 1);

    let max = CursorParams::new(None, Some(10), 999);
    assert_eq!(max.limit, MAX_PER_PAGE);
}
