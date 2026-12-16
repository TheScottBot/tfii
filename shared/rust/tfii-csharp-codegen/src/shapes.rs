//! What kind of C# each schema definition becomes, so a reference to it is
//! read and written the right way wherever it appears.

use std::collections::BTreeMap;

use serde_json::{Map, Value};
use tfii_rust_codegen::schema_reading::{DefinitionShape, definition_shape};

use crate::csharp_names::string_literal;

/// The C# a definition becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// A sealed record of fields.
    Object,
    /// An abstract record with one nested sealed record per alternative.
    Choice,
    /// A C# enumeration, read and written through its `Wire` class.
    Enumeration,
    BoundedString,
    BoundedInteger,
    BoundedList,
    /// A definition that is only a boolean: C#'s `bool` itself.
    Boolean,
    /// A reference that may also be null.
    Nullable,
}

/// The type a field holds: a definition, or a boolean written inline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldType {
    Definition(String),
    InlineBoolean,
}

/// Every definition's shape, by name.
pub struct Shapes {
    by_name: BTreeMap<String, Shape>,
}

impl Shapes {
    /// Reads each definition's shape the way `generate::definition_source`
    /// chooses its C#, so the two always agree.
    #[must_use]
    pub fn read(definitions: &Map<String, Value>) -> Self {
        let by_name = definitions
            .iter()
            .filter_map(|(name, definition)| {
                shape_of(definition).map(|shape| (name.clone(), shape))
            })
            .collect();
        Self { by_name }
    }

    #[must_use]
    pub fn shape(&self, name: &str) -> Option<Shape> {
        self.by_name.get(name).copied()
    }

    /// The C# type a field of `field_type` holds.
    #[must_use]
    pub fn csharp_type(&self, field_type: &FieldType) -> String {
        match field_type {
            FieldType::InlineBoolean => "bool".to_owned(),
            FieldType::Definition(name) if self.shape(name) == Some(Shape::Boolean) => {
                "bool".to_owned()
            }
            FieldType::Definition(name) => name.clone(),
        }
    }

    /// An expression reading `element_expression` as `field_type`; an inline
    /// boolean reports a refusal under `owner_type`.
    #[must_use]
    pub fn reader(
        &self,
        field_type: &FieldType,
        element_expression: &str,
        owner_type: &str,
    ) -> String {
        match field_type {
            FieldType::InlineBoolean => format!(
                "ProtocolJson.ReadBoolean({element_expression}, {})",
                string_literal(owner_type)
            ),
            FieldType::Definition(name) => match self.shape(name) {
                Some(Shape::Boolean) => format!(
                    "ProtocolJson.ReadBoolean({element_expression}, {})",
                    string_literal(name)
                ),
                Some(Shape::Enumeration) => format!("{name}Wire.FromJson({element_expression})"),
                _ => format!("{name}.FromJson({element_expression})"),
            },
        }
    }

    /// A statement writing `value_expression`, of `field_type`, to `writer`.
    #[must_use]
    pub fn writer(&self, field_type: &FieldType, value_expression: &str) -> String {
        let is_boolean = match field_type {
            FieldType::InlineBoolean => true,
            FieldType::Definition(name) => self.shape(name) == Some(Shape::Boolean),
        };
        if is_boolean {
            format!("writer.WriteBooleanValue({value_expression});")
        } else {
            format!("{value_expression}.WriteJson(writer);")
        }
    }
}

/// A definition's shape, or `None` for one the generator refuses, which
/// `generate::definition_source` reports with its path.
fn shape_of(definition: &Value) -> Option<Shape> {
    Some(match definition_shape(definition, "").ok()? {
        DefinitionShape::Enumeration(_) => Shape::Enumeration,
        DefinitionShape::Nullable(_) => Shape::Nullable,
        DefinitionShape::Choice(_) => Shape::Choice,
        DefinitionShape::Object => Shape::Object,
        DefinitionShape::BoundedString(_) => Shape::BoundedString,
        DefinitionShape::BoundedInteger(_) => Shape::BoundedInteger,
        DefinitionShape::BoundedList(_) => Shape::BoundedList,
        DefinitionShape::Boolean => Shape::Boolean,
    })
}
