//! The two bounds `typify` does not enforce, as generic types. The generator
//! uses them for every integer and array definition in the schema, with the
//! limits read from the schema, so no limit is written twice.

use std::fmt;
use std::marker::PhantomData;

use serde::de::{Error as _, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// An integer that lies within `MIN` and `MAX`, both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BoundedInteger<const MIN: i64, const MAX: i64>(i64);

impl<const MIN: i64, const MAX: i64> BoundedInteger<MIN, MAX> {
    /// The value, or `None` when it lies outside the bounds.
    #[must_use]
    pub const fn new(value: i64) -> Option<Self> {
        if value >= MIN && value <= MAX {
            Some(Self(value))
        } else {
            None
        }
    }

    /// For constants: a value outside the bounds fails to compile.
    ///
    /// # Panics
    ///
    /// When called at run time with a value outside the bounds.
    #[must_use]
    pub const fn new_const(value: i64) -> Self {
        match Self::new(value) {
            Some(bounded) => bounded,
            None => panic!("a constant lies outside its bounds"),
        }
    }

    #[must_use]
    pub const fn get(self) -> i64 {
        self.0
    }
}

impl<const MIN: i64, const MAX: i64> Serialize for BoundedInteger<MIN, MAX> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i64(self.0)
    }
}

impl<'de, const MIN: i64, const MAX: i64> Deserialize<'de> for BoundedInteger<MIN, MAX> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = i64::deserialize(deserializer)?;
        Self::new(value)
            .ok_or_else(|| D::Error::custom(format_args!("{value} lies outside {MIN} to {MAX}")))
    }
}

/// A list of at most `MAX` values.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BoundedVec<T, const MAX: usize>(Vec<T>);

impl<T, const MAX: usize> BoundedVec<T, MAX> {
    /// The list, or `None` when it holds more than `MAX` values.
    #[must_use]
    pub fn new(values: Vec<T>) -> Option<Self> {
        (values.len() <= MAX).then_some(Self(values))
    }

    #[must_use]
    pub fn as_slice(&self) -> &[T] {
        &self.0
    }

    #[must_use]
    pub fn into_vec(self) -> Vec<T> {
        self.0
    }
}

impl<T, const MAX: usize> Default for BoundedVec<T, MAX> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T, const MAX: usize> std::ops::Deref for BoundedVec<T, MAX> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.0
    }
}

impl<T: Serialize, const MAX: usize> Serialize for BoundedVec<T, MAX> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de, T: Deserialize<'de>, const MAX: usize> Deserialize<'de> for BoundedVec<T, MAX> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_seq(BoundedSequenceVisitor {
            element_type: PhantomData,
        })
    }
}

/// Reads a sequence and stops at the first value past `MAX`, so an oversized
/// list is refused without being collected.
struct BoundedSequenceVisitor<T, const MAX: usize> {
    element_type: PhantomData<T>,
}

impl<'de, T: Deserialize<'de>, const MAX: usize> Visitor<'de> for BoundedSequenceVisitor<T, MAX> {
    type Value = BoundedVec<T, MAX>;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "a list of at most {MAX} values")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Self::Value, A::Error> {
        let mut values = Vec::with_capacity(sequence.size_hint().unwrap_or(0).min(MAX));
        while let Some(value) = sequence.next_element()? {
            if values.len() == MAX {
                return Err(A::Error::custom(format_args!("more than {MAX} values")));
            }
            values.push(value);
        }
        Ok(BoundedVec(values))
    }
}

#[cfg(test)]
mod tests {
    use super::{BoundedInteger, BoundedVec};

    type Percentage = BoundedInteger<0, 100>;
    type Pair = BoundedVec<u8, 2>;

    #[test]
    fn integers_at_either_limit_are_accepted() {
        assert_eq!(
            serde_json::from_str::<Percentage>("0")
                .map(Percentage::get)
                .ok(),
            Some(0)
        );
        assert_eq!(
            serde_json::from_str::<Percentage>("100")
                .map(Percentage::get)
                .ok(),
            Some(100)
        );
    }

    #[test]
    fn integers_past_either_limit_are_refused() {
        assert!(serde_json::from_str::<Percentage>("-1").is_err());
        assert!(serde_json::from_str::<Percentage>("101").is_err());
        assert_eq!(Percentage::new(101), None);
    }

    #[test]
    fn fractions_are_refused_as_integers() {
        assert!(serde_json::from_str::<Percentage>("1.5").is_err());
    }

    #[test]
    fn lists_up_to_the_limit_are_accepted_and_round_trip() {
        let pair: Pair = serde_json::from_str("[1,2]").expect("two values fit");
        assert_eq!(pair.as_slice(), &[1, 2]);
        assert_eq!(serde_json::to_string(&pair).ok().as_deref(), Some("[1,2]"));
    }

    #[test]
    fn lists_past_the_limit_are_refused() {
        assert!(serde_json::from_str::<Pair>("[1,2,3]").is_err());
        assert_eq!(Pair::new(vec![1, 2, 3]), None);
    }
}
