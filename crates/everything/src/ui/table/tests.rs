use super::signature;
use crate::domain::columns::{Columns, Mark};
use crate::domain::order::Column;

fn named(layout: &Columns) -> String {
    signature(&layout.visible().collect::<Vec<_>>())
}

#[test]
fn the_table_identity_changes_with_the_visible_columns_only() {
    let mut layout = Columns::default();
    let before = named(&layout);
    layout.set_width(Column::Name, 300.0);
    assert_eq!(named(&layout), before);
    layout.toggle(Column::Size, Mark::Shown);
    assert_ne!(named(&layout), before);
}
