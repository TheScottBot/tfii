//! Reads list bounds from the generated types, so no schema limit is written
//! twice (datum 0.7).

use std::marker::PhantomData;

use tfii_protocol::bounded::BoundedVec;

/// The most values a generated bounded list type holds, for example
/// `list_capacity(PhantomData::<ThingList>)`.
#[must_use]
pub const fn list_capacity<Element, const MAXIMUM: usize>(
    _list_type: PhantomData<BoundedVec<Element, MAXIMUM>>,
) -> usize {
    MAXIMUM
}
