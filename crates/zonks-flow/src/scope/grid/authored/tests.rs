//! Mermaid 12.4.1's `placement.spec.ts` cases (the placement map and inline
//! metadata already merged, as the caller merges them).
use super::*;

fn item(id: u32, row: Option<i64>, column: Option<i64>) -> CellPlacement {
    CellPlacement {
        row,
        column,
        ..CellPlacement::new(Endpoint::Node(NodeId(id)))
    }
}

/// Each item's (row, column).
fn cells_of(items: &[CellPlacement], columns: u32) -> Vec<(i64, i64)> {
    let cells = resolve(items, columns).expect("no conflict");
    items
        .iter()
        .map(|c| {
            *cells
                .iter()
                .find(|(_, s)| s.items.iter().any(|(e, _)| *e == c.item))
                .expect("a placed item")
                .0
        })
        .collect()
}

#[test]
fn full_partial_automatic_and_sparse_cells() {
    let mut items = vec![
        item(0, Some(1), Some(1)),
        item(1, Some(100), Some(3)),
        item(2, Some(2), Some(2)),
        item(3, Some(2), Some(2)),
        item(4, Some(1), None),
        item(5, None, Some(1)),
        item(6, None, None),
        item(7, None, None),
        // `map-only` and `metadata-wins` (the inline column over the map's).
        item(8, Some(3), Some(3)),
        item(9, Some(4), Some(4)),
    ];
    items[2].horizontal = CellAlign::Start;
    items[3].horizontal = CellAlign::End;
    for i in [2, 3] {
        items[i].vertical = CellAlign::End;
    }
    assert_eq!(
        cells_of(&items, 3),
        [(1, 1), (100, 3), (2, 2), (2, 2), (1, 2), (2, 1), (1, 3), (2, 3), (3, 3), (4, 4)]
    );
    let cells = resolve(&items, 3).expect("no conflict");
    let stack = &cells[&(2, 2)];
    assert_eq!(
        stack.items,
        [(Endpoint::Node(NodeId(2)), CellAlign::Start), (Endpoint::Node(NodeId(3)), CellAlign::End)]
    );
    assert_eq!(stack.vertical, CellAlign::End);
}

#[test]
fn partial_cursors_pass_cells_other_modes_took() {
    let items = [
        item(0, Some(1), Some(1)),
        item(1, Some(1), None),
        item(2, None, Some(2)),
        item(3, None, None),
        item(4, Some(1), None),
        item(5, None, Some(2)),
        item(6, None, None),
    ];
    assert_eq!(cells_of(&items, 3), [(1, 1), (1, 2), (2, 2), (1, 3), (1, 4), (3, 2), (2, 1)]);
}

#[test]
fn signed_coordinates_and_stacks_leave_automatic_placement_at_one() {
    let items = [
        item(0, Some(-2), Some(0)),
        item(1, Some(-2), Some(0)),
        item(2, Some(-2), None),
        item(3, None, Some(0)),
        item(4, None, None),
        item(5, Some(0), Some(0)),
    ];
    assert_eq!(cells_of(&items, 0), [(-2, 0), (-2, 0), (-2, 1), (1, 0), (1, 1), (0, 0)]);
}

#[test]
fn automatic_columns_are_the_square_root_rounded_up() {
    let items: Vec<_> = (0..5).map(|i| item(i, None, None)).collect();
    assert_eq!(cells_of(&items, 0), [(1, 1), (1, 2), (1, 3), (2, 1), (2, 2)]);
    assert_eq!(cells_of(&items[..4], 0), [(1, 1), (1, 2), (2, 1), (2, 2)]);
    assert_eq!(cells_of(&items[..1], 0), [(1, 1)]);
}

#[test]
fn a_stack_needs_one_vertical_alignment() {
    let mut items = [item(0, Some(1), Some(1)), item(1, Some(1), Some(1))];
    items[0].vertical = CellAlign::Start;
    items[1].vertical = CellAlign::End;
    let Err(LayoutError::ConstraintConflict(d)) = resolve(&items, 0) else {
        panic!("a conflicting stack resolved");
    };
    assert_eq!(d.code, "grid-cell-alignment-conflict");
    assert!(d.message.contains("cell (1, 1)"), "{}", d.message);
}
