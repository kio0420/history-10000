//! `tick` 與歷史年份互換。負數為公元前；沒有公元 0 年。

pub fn year_of(start_year: i32, tick: u32) -> i32 {
    let year = start_year.saturating_add_unsigned(tick);
    if start_year < 0 && year >= 0 {
        year.saturating_add(1)
    } else {
        year
    }
}

#[test]
fn skips_year_zero() {
    assert_eq!(year_of(-500, 0), -500);
    assert_eq!(year_of(-500, 499), -1);
    assert_eq!(year_of(-500, 500), 1);
    assert_eq!(year_of(-500, 999), 500);
}
