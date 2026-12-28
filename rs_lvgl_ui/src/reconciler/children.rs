//! Key matching, stable-order reuse and minimal native moves.

use super::{create, delete_subtree, update, Counters, MountedNode};
use crate::events::EventQueue;
use crate::node::{Key, Node};
use crate::UiError;
use alloc::{collections::BTreeMap, rc::Rc, vec, vec::Vec};
use core::ptr::NonNull;
use rs_lvgl_sys::lv_obj_t;

/// Ordered form of an explicit key used for child matching.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum MatchKey {
    Named(&'static str),
    Id(u64),
}

impl MatchKey {
    fn of(key: Key) -> Option<Self> {
        match key {
            Key::Auto => None,
            Key::Named(name) => Some(Self::Named(name)),
            Key::Id(id) => Some(Self::Id(id)),
        }
    }
}

pub(super) fn reconcile_children<M: Clone + 'static>(
    parent: NonNull<lv_obj_t>,
    mut old_children: Vec<MountedNode<M>>,
    new_children: Vec<Node<M>>,
    #[cfg(feature = "components")] text_rows: Option<crate::components::virtual_list::TextRows>,
    queue: &Rc<EventQueue<M>>,
    counters: &mut Counters,
    first_index: i32,
) -> Result<Vec<MountedNode<M>>, UiError> {
    #[cfg(feature = "components")]
    let new_children = if let Some(rows) = text_rows {
        // Only the marker and private text slots can use this path. Public
        // children and externally reordered objects require normal matching.
        let mut explicit = new_children;
        if explicit.len() == 1
            && !old_children.is_empty()
            && old_children.iter().all(|old| old.key == Key::Auto)
            && old_children[1..].iter().all(is_text_slot)
            && in_native_order(parent, &old_children, first_index)
        {
            let result = update_text_slots(
                parent,
                &mut old_children,
                explicit.pop().unwrap(),
                rows,
                queue,
                counters,
            );
            if let Err(error) = result {
                for child in old_children {
                    delete_subtree(child, counters);
                }
                return Err(error);
            }
            return Ok(old_children);
        }
        explicit.splice(1..1, rows.labels());
        explicit
    } else {
        new_children
    };
    // A stable key sequence needs no match map. A permutation needs only
    // indices, not another contiguous allocation of all mounted children.
    let same_order = old_children.len() == new_children.len()
        && old_children
            .iter()
            .zip(&new_children)
            .all(|(old, new)| old.key == new.key);
    let mut keyed = BTreeMap::new();
    let reuse = if same_order {
        true
    } else {
        for (index, child) in old_children.iter().enumerate() {
            if let Some(key) = MatchKey::of(child.key) {
                keyed.insert(key, index);
            }
        }
        match align_permutation(&mut old_children, &new_children, &keyed) {
            Ok(matched) => matched,
            Err(error) => {
                for old in old_children {
                    delete_subtree(old, counters);
                }
                return Err(error);
            }
        }
    };
    if reuse {
        drop(keyed);
        for (index, child) in new_children.into_iter().enumerate() {
            if let Err(error) = update(&mut old_children[index], child, queue, counters, index) {
                // The parent has moved these children out. Every native object
                // must be retired before their retained descriptors are dropped.
                for old in old_children {
                    delete_subtree(old, counters);
                }
                return Err(error);
            }
        }
        // Raw/custom code may have changed native order independently.
        if !in_native_order(parent, &old_children, first_index) {
            reorder(parent, &old_children, first_index, counters);
        }
        return Ok(old_children);
    }

    let mut result = Vec::new();
    if result.try_reserve_exact(new_children.len()).is_err() {
        for old in old_children {
            delete_subtree(old, counters);
        }
        return Err(UiError::Allocation);
    }
    let mut available: Vec<Option<MountedNode<M>>> = old_children.into_iter().map(Some).collect();
    let mut auto_cursor = 0usize;

    for (index, child) in new_children.into_iter().enumerate() {
        let matched = match MatchKey::of(child.key) {
            None => {
                let mut found = None;
                for (index, candidate) in available.iter().enumerate().skip(auto_cursor) {
                    if candidate
                        .as_ref()
                        .map(|candidate| candidate.key == Key::Auto)
                        .unwrap_or(false)
                    {
                        found = Some(index);
                        break;
                    }
                }
                if let Some(index) = found {
                    auto_cursor = index + 1;
                }
                found
            }
            Some(key) => keyed.remove(&key),
        };

        let next = match matched {
            Some(old_index) => {
                let mut existing = available[old_index]
                    .take()
                    .expect("matched mounted child is present");
                match update(&mut existing, child, queue, counters, index) {
                    Ok(()) => Ok(existing),
                    Err(error) => {
                        delete_subtree(existing, counters);
                        Err(error)
                    }
                }
            }
            None => create(parent, child, queue, counters, index),
        };
        match next {
            Ok(node) => result.push(node),
            Err(error) => {
                // These nodes have been moved out of the parent's Rust tree.
                // Delete their native objects before releasing retained buffers;
                // the caller will then delete the now-empty parent on failure.
                for node in result.into_iter().chain(available.into_iter().flatten()) {
                    delete_subtree(node, counters);
                }
                return Err(error);
            }
        }
    }

    for child in available.into_iter().flatten() {
        delete_subtree(child, counters);
    }

    // Appends and removals often leave the remaining objects in order.
    if !in_native_order(parent, &result, first_index) {
        reorder(parent, &result, first_index, counters);
    }
    Ok(result)
}

#[cfg(feature = "components")]
fn is_text_slot<M: Clone + 'static>(old: &MountedNode<M>) -> bool {
    matches!(old.interaction.placement, crate::scroll::Placement::Row(_))
        && matches!(
            &old.props,
            super::Props::Label {
                text: crate::widgets::LabelText::Shared(_),
                ..
            }
        )
}

#[cfg(feature = "components")]
fn update_text_slots<M: Clone + 'static>(
    parent: NonNull<lv_obj_t>,
    children: &mut Vec<MountedNode<M>>,
    marker: Node<M>,
    rows: crate::components::virtual_list::TextRows,
    queue: &Rc<EventQueue<M>>,
    counters: &mut Counters,
) -> Result<(), UiError> {
    use crate::components::virtual_list::TextRows;
    use crate::scroll::Placement;
    use crate::widgets::LabelText;

    let count = 1 + rows.0.len();
    children
        .try_reserve_exact(count.saturating_sub(children.len()))
        .map_err(|_| UiError::Allocation)?;
    update(&mut children[0], marker, queue, counters, 0)?;
    for (i, (y, height, text)) in rows.0.into_vec().into_iter().enumerate() {
        let Some(old) = children.get_mut(i + 1) else {
            let label = TextRows::label(height, y, text);
            children.push(create(parent, label, queue, counters, i + 1)?);
            continue;
        };
        // Private slots have fixed style and no handlers. Patch in the same
        // position, text, height order as an ordinary label update.
        if old.interaction.placement != Placement::Row(y) {
            old.interaction.placement = Placement::Row(y);
            old.interaction.placement.position_row(old.obj);
        }
        let super::Props::Label {
            text: LabelText::Shared(previous),
            ..
        } = &old.props
        else {
            unreachable!("checked private text slot")
        };
        if !previous.unchanged(&text) {
            let props = super::Props::Label {
                text: LabelText::Shared(text),
                text_overflow: crate::TextOverflow::Clip,
            };
            crate::widgets::apply_props::<M>(
                old.obj,
                old.parts,
                &props,
                Some(&old.props),
                None,
                &mut old.retained,
            )?;
            old.props = props;
        }
        if old.style.height != crate::px(height) {
            // SAFETY: a live private row always owns an explicit positive
            // pixel height on its default main selector.
            unsafe { rs_lvgl_sys::lv_obj_set_style_height(old.obj.as_ptr(), i32::from(height), 0) };
            old.style.height = crate::px(height);
        }
    }
    // Keep capacity for the next boundary crossing, never hidden native rows.
    for child in children.drain(count..) {
        delete_subtree(child, counters);
    }
    Ok(())
}

/// Match before swapping so a changed key set can use the normal insert/delete
/// path with the original indices. Auto siblings retain their relative order.
fn align_permutation<M: Clone + 'static>(
    old: &mut [MountedNode<M>],
    new: &[Node<M>],
    keyed: &BTreeMap<MatchKey, usize>,
) -> Result<bool, UiError> {
    if old.len() != new.len() {
        return Ok(false);
    }
    let mut destinations = Vec::new();
    destinations
        .try_reserve_exact(old.len())
        .map_err(|_| UiError::Allocation)?;
    destinations.resize(old.len(), usize::MAX);
    let mut auto = old
        .iter()
        .enumerate()
        .filter(|(_, child)| child.key == Key::Auto);
    for (to, child) in new.iter().enumerate() {
        let from = match MatchKey::of(child.key) {
            Some(key) => keyed.get(&key).copied(),
            None => auto.next().map(|(i, _)| i),
        };
        let Some(from) = from else { return Ok(false) };
        if destinations[from] != usize::MAX {
            return Ok(false);
        }
        destinations[from] = to;
    }
    // Each swap puts one child at its final index. Move its destination
    // with it, leaving all native moves to the LIS pass after updates.
    for i in 0..old.len() {
        while destinations[i] != i {
            let to = destinations[i];
            old.swap(i, to);
            destinations.swap(i, to);
        }
    }
    Ok(true)
}

fn in_native_order<M: Clone + 'static>(
    parent: NonNull<lv_obj_t>,
    children: &[MountedNode<M>],
    first_index: i32,
) -> bool {
    children.iter().enumerate().all(|(i, child)| {
        // SAFETY: the parent is live. Indexed access reads the native child
        // array directly, whereas lv_obj_get_index scans from the first sibling.
        let actual =
            unsafe { rs_lvgl_sys::lv_obj_get_child(parent.as_ptr(), first_index + i as i32) };
        actual == child.obj.as_ptr()
    })
}

/// LVGL scans siblings for each get_index. On large permutations, map the
/// native child array back to desired positions using the LIS scratch space.
fn native_positions<M: Clone + 'static>(
    parent: NonNull<lv_obj_t>,
    children: &[MountedNode<M>],
    first_index: i32,
    scratch: &mut Vec<usize>,
) -> Vec<i32> {
    let mut positions = Vec::with_capacity(children.len());
    if children.len() >= 128 {
        scratch.extend(0..children.len());
        scratch.sort_unstable_by_key(|&i| children[i].obj);
        positions.resize(children.len(), 0);
        for native in 0..children.len() {
            // SAFETY: the parent is live. No object moves during this scan.
            let obj = unsafe {
                rs_lvgl_sys::lv_obj_get_child(parent.as_ptr(), first_index + native as i32)
            };
            let Ok(slot) = scratch.binary_search_by_key(&obj, |&i| children[i].obj.as_ptr()) else {
                // An unmanaged sibling may be interleaved with mounted children.
                positions.clear();
                break;
            };
            positions[scratch[slot]] = native as i32;
        }
        if !positions.is_empty() {
            return positions;
        }
    }
    for child in children {
        // SAFETY: every mounted object is live and parented.
        let index = unsafe { rs_lvgl_sys::lv_obj_get_index(child.obj.as_ptr()) };
        positions.push(index - first_index);
    }
    positions
}

/// Move only the children that are not part of a longest increasing
/// subsequence of their current positions. This preserves object identity and
/// touches the minimum number of objects for the new order.
fn reorder<M: Clone + 'static>(
    parent: NonNull<lv_obj_t>,
    children: &[MountedNode<M>],
    first_index: i32,
    counters: &mut Counters,
) {
    if children.len() < 2 {
        return;
    }
    let mut scratch = Vec::with_capacity(children.len());
    let current = native_positions(parent, children, first_index, &mut scratch);
    scratch.clear();
    let keep = lis_keep(&current, scratch);
    // Insert each run from right to left, immediately before its next kept
    // sibling (or the end). Final absolute indices are not valid while other
    // children still have to move across the kept siblings.
    let mut anchor = i32::MAX;
    let mut insert_at = first_index + children.len() as i32;
    for (i, child) in children.iter().enumerate().rev() {
        if keep[i] {
            if i > 0 && !keep[i - 1] {
                anchor = current[i];
                // SAFETY: the kept sibling remains live throughout the moves.
                insert_at = unsafe { rs_lvgl_sys::lv_obj_get_index(child.obj.as_ptr()) };
            }
            continue;
        }
        // Unmoved children retain their relative order with the anchor.
        // Removing one from its left shifts the insertion point left too.
        if current[i] < anchor {
            insert_at -= 1;
        }
        // SAFETY: the live child's destination lies in the same parent.
        unsafe { rs_lvgl_sys::lv_obj_move_to_index(child.obj.as_ptr(), insert_at) };
        counters.moved += 1;
    }
}

/// Indices kept in place: a longest strictly increasing subsequence of
/// `values`, computed in O(n log n) with patience sorting.
fn lis_keep(values: &[i32], mut tails: Vec<usize>) -> Vec<bool> {
    let mut keep = vec![false; values.len()];
    if values.is_empty() {
        return keep;
    }
    // `tails[k]` is the index of the smallest tail of an increasing
    // subsequence of length `k + 1`.
    debug_assert!(tails.is_empty());
    let mut previous = vec![usize::MAX; values.len()];
    for (i, value) in values.iter().enumerate() {
        let position = tails.partition_point(|&tail| values[tail] < *value);
        if position > 0 {
            previous[i] = tails[position - 1];
        }
        if position == tails.len() {
            tails.push(i);
        } else {
            tails[position] = i;
        }
    }
    let mut index = *tails.last().expect("non-empty input has a tail");
    loop {
        keep[index] = true;
        if previous[index] == usize::MAX {
            break;
        }
        index = previous[index];
    }
    keep
}

#[cfg(test)]
mod tests {
    use super::lis_keep;

    #[test]
    fn lis_marks_a_permutation_minimal_move_set() {
        // Move the first item to the end: only one element leaves the LIS.
        assert_eq!(
            lis_keep(&[1, 2, 3, 4, 0], Vec::new()),
            vec![true, true, true, true, false]
        );
        // Move the last item to the front: only one element leaves the LIS.
        assert_eq!(
            lis_keep(&[4, 0, 1, 2, 3], Vec::new()),
            vec![false, true, true, true, true]
        );
        // Swap the two ends: two elements leave the LIS.
        let keep = lis_keep(&[4, 1, 2, 3, 0], Vec::new());
        assert_eq!(keep.iter().filter(|kept| !**kept).count(), 2);
    }
}
