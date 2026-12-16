//! What every generator reads from a checked schema the same way, whatever
//! language it writes: wire names split into words, literals, wrapped
//! descriptions, an object's constants and fields, how a choice tells its
//! alternatives apart, and the protocol's fixed values. The Swift and C#
//! generators share it, so a rule changes in one place (datum 0.7).

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use crate::schema_rules::{self, MAX_MESSAGE_BYTES_KEY, PROTOCOL_VERSION_KEY};

/// The schema, read from `schema_path` once it has passed the schema rules.
///
/// # Errors
///
/// When the file cannot be read or parsed, or breaks a schema rule.
pub fn read_checked_schema(schema_path: &str) -> Result<Value, String> {
    let text = std::fs::read_to_string(schema_path)
        .map_err(|read_error| format!("cannot read {schema_path}: {read_error}"))?;
    let schema = serde_json::from_str(&text)
        .map_err(|parse_error| format!("cannot parse {schema_path}: {parse_error}"))?;
    match schema_rules::check(&schema).as_slice() {
        [] => Ok(schema),
        problems => Err(format!(
            "{schema_path} breaks the schema rules:\n{}",
            problems.join("\n")
        )),
    }
}

/// The definition a `$ref` names, when it refers into `$defs`.
#[must_use]
pub fn definition_name(reference: &str) -> Option<&str> {
    reference.strip_prefix("#/$defs/")
}

/// The words of a wire name, which may join them with underscores, dots or
/// hyphens, such as `display_name` or `things.list`.
fn wire_words(wire_name: &str) -> impl Iterator<Item = &str> {
    wire_name
        .split(['_', '.', '-'])
        .filter(|word| !word.is_empty())
}

/// `word` with its first character in upper case.
fn capitalised(word: &str) -> String {
    let mut characters = word.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}

/// `display_name` becomes `DisplayName`.
#[must_use]
pub fn upper_camel_name(wire_name: &str) -> String {
    wire_words(wire_name).map(capitalised).collect()
}

/// `display_name` becomes `displayName`.
#[must_use]
pub fn lower_camel_name(wire_name: &str) -> String {
    let mut joined = String::new();
    for (index, word) in wire_words(wire_name).enumerate() {
        if index == 0 {
            joined.push_str(&word.to_lowercase());
        } else {
            joined.push_str(&capitalised(word));
        }
    }
    joined
}

/// A string literal as Swift and C# both write one. Wire names in the schema
/// are plain text, so only a backslash and a quotation mark need escaping.
#[must_use]
pub fn quoted_literal(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// An integer literal with its digits grouped in threes by underscores, as
/// Swift and C# both allow.
#[must_use]
pub fn grouped_integer_literal(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let grouped: Vec<String> = digits
        .as_bytes()
        .rchunks(3)
        .rev()
        .map(|group| String::from_utf8_lossy(group).into_owned())
        .collect();
    let sign = if value < 0 { "-" } else { "" };
    format!("{sign}{}", grouped.join("_"))
}

/// `text` wrapped into lines of at most `width` characters where its words
/// allow, for documentation comments that no formatter wraps.
#[must_use]
pub fn wrapped_lines(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current_line = String::new();
    for word in text.split_whitespace() {
        if !current_line.is_empty() && current_line.len() + 1 + word.len() > width {
            lines.push(std::mem::take(&mut current_line));
        }
        if !current_line.is_empty() {
            current_line.push(' ');
        }
        current_line.push_str(word);
    }
    if !current_line.is_empty() {
        lines.push(current_line);
    }
    lines
}

/// The raw values of a definition that is a string constant or an
/// enumeration of strings, or `None` when it is neither, refused when the
/// constant or an enumerated value is not a string.
fn string_values<'schema>(
    definition: &'schema Value,
    path: &str,
) -> Result<Option<Vec<&'schema str>>, String> {
    if let Some(constant) = definition.get("const") {
        let constant = constant
            .as_str()
            .ok_or(format!("{path}: only string constants are supported"))?;
        return Ok(Some(vec![constant]));
    }
    let Some(values) = definition.get("enum").and_then(Value::as_array) else {
        return Ok(None);
    };
    values
        .iter()
        .map(Value::as_str)
        .collect::<Option<Vec<_>>>()
        .map(Some)
        .ok_or(format!(
            "{path}: only enumerations of strings are supported"
        ))
}

/// An inclusive range: of a string's length, or of an integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub minimum: i64,
    pub maximum: i64,
}

/// A list's element definition and its largest count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListBounds<'schema> {
    pub element_type: &'schema str,
    pub maximum_count: i64,
}

/// What a definition is, read the one way every generator reads it.
pub enum DefinitionShape<'schema> {
    /// A string constant or an enumeration of strings, with its raw values.
    Enumeration(Vec<&'schema str>),
    /// A reference to the named definition, or null.
    Nullable(&'schema str),
    /// A choice between objects.
    Choice(&'schema [Value]),
    Object,
    /// A string whose length in Unicode scalars lies within the bounds.
    BoundedString(Bounds),
    /// An integer within the bounds.
    BoundedInteger(Bounds),
    BoundedList(ListBounds<'schema>),
    Boolean,
}

/// The shape of the definition at `path`.
///
/// # Errors
///
/// When the definition is a shape no generator supports, or lacks a bound
/// its shape needs.
pub fn definition_shape<'schema>(
    definition: &'schema Value,
    path: &str,
) -> Result<DefinitionShape<'schema>, String> {
    if let Some(raw_values) = string_values(definition, path)? {
        return Ok(DefinitionShape::Enumeration(raw_values));
    }
    if let Some(alternatives) = definition.get("oneOf").and_then(Value::as_array) {
        return Ok(nullable_reference(alternatives).map_or(
            DefinitionShape::Choice(alternatives),
            DefinitionShape::Nullable,
        ));
    }
    let limit = |key: &str| {
        definition
            .get(key)
            .and_then(Value::as_i64)
            .ok_or(format!("{path}: no {key}"))
    };
    match definition.get("type").and_then(Value::as_str) {
        Some("object") => Ok(DefinitionShape::Object),
        Some("string") => {
            let bound = |key: &str| definition.get(key).and_then(Value::as_i64).unwrap_or(0);
            Ok(DefinitionShape::BoundedString(Bounds {
                minimum: bound("minLength"),
                maximum: bound("maxLength"),
            }))
        }
        Some("integer") => Ok(DefinitionShape::BoundedInteger(Bounds {
            minimum: limit("minimum")?,
            maximum: limit("maximum")?,
        })),
        Some("array") => Ok(DefinitionShape::BoundedList(ListBounds {
            element_type: definition
                .pointer("/items/$ref")
                .and_then(Value::as_str)
                .and_then(definition_name)
                .ok_or(format!("{path}: items must be a reference into $defs"))?,
            maximum_count: limit("maxItems")?,
        })),
        Some("boolean") => Ok(DefinitionShape::Boolean),
        _ => Err(format!("{path}: this shape is not supported")),
    }
}

/// The referenced type, when a choice is between one reference and null.
#[must_use]
pub fn nullable_reference(alternatives: &[Value]) -> Option<&str> {
    let is_null =
        |alternative: &Value| alternative.get("type").and_then(Value::as_str) == Some("null");
    match alternatives {
        [first, second] if is_null(second) => reference_of(first),
        [first, second] if is_null(first) => reference_of(second),
        _ => None,
    }
}

fn reference_of(alternative: &Value) -> Option<&str> {
    definition_name(alternative.get("$ref")?.as_str()?)
}

/// What an object's property holds, once it is known not to be a constant.
pub enum PropertyKind<'schema> {
    /// A named definition in `$defs`, which carries any bounds.
    Definition(&'schema str),
    /// A boolean written in place, which needs no bounds.
    InlineBoolean,
}

/// What the property at `path` holds. Bounded strings, integers and arrays
/// must be named definitions, so their bounds have one generated type to
/// live in.
///
/// # Errors
///
/// When the property is neither a reference into `$defs` nor a boolean.
pub fn property_kind<'schema>(
    property: &'schema Value,
    path: &str,
) -> Result<PropertyKind<'schema>, String> {
    if let Some(reference) = property.get("$ref").and_then(Value::as_str) {
        return definition_name(reference)
            .map(PropertyKind::Definition)
            .ok_or(format!("{path}: only references into $defs are supported"));
    }
    match property.get("type").and_then(Value::as_str) {
        Some("boolean") => Ok(PropertyKind::InlineBoolean),
        _ => Err(format!(
            "{path}: a property must be a $ref, a boolean or a constant; make it a definition in $defs"
        )),
    }
}

/// One property of an object that holds a value, as opposed to a constant.
pub struct PropertyField<'schema> {
    pub wire_name: String,
    pub property: &'schema Value,
    pub path: String,
    pub required: bool,
    pub description: Option<String>,
}

/// An object's properties: constants, whose value the schema fixes, and
/// fields. Required fields come first, in the schema's `required` order, then
/// optional ones by name, so the order never depends on how the JSON map
/// iterates, and so a language can give the optional ones a default.
pub struct ObjectProperties<'schema> {
    pub constants: Vec<(String, String)>,
    pub fields: Vec<PropertyField<'schema>>,
}

impl<'schema> ObjectProperties<'schema> {
    /// Reads the object at `node`.
    ///
    /// # Errors
    ///
    /// When a required name is not declared, or a constant is not a string.
    pub fn read(node: &'schema Value, path: &str) -> Result<Self, String> {
        let declared: Option<&'schema Map<String, Value>> =
            node.get("properties").and_then(Value::as_object);
        let required: Vec<&str> = node
            .get("required")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |names| {
                names.iter().filter_map(Value::as_str).collect()
            });
        let mut ordered_names: Vec<&str> = required.clone();
        let mut optional_names: Vec<&str> = declared
            .into_iter()
            .flat_map(Map::keys)
            .map(String::as_str)
            .filter(|name| !required.contains(name))
            .collect();
        optional_names.sort_unstable();
        ordered_names.extend(optional_names);
        let mut read = Self {
            constants: Vec::new(),
            fields: Vec::new(),
        };
        for wire_name in ordered_names {
            let property_path = format!("{path}/properties/{wire_name}");
            let property = declared
                .and_then(|properties| properties.get(wire_name))
                .ok_or(format!("{property_path}: required but not declared"))?;
            if let Some(constant) = property.get("const") {
                let constant = constant.as_str().ok_or(format!(
                    "{property_path}: only string constants are supported"
                ))?;
                read.constants
                    .push((wire_name.to_owned(), constant.to_owned()));
                continue;
            }
            read.fields.push(PropertyField {
                wire_name: wire_name.to_owned(),
                property,
                path: property_path,
                required: required.contains(&wire_name),
                description: property
                    .get("description")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            });
        }
        Ok(read)
    }

    /// The value of the constant named `wire_name`, when there is one.
    #[must_use]
    pub fn constant(&self, wire_name: &str) -> Option<&str> {
        self.constants
            .iter()
            .find(|(constant_name, _)| constant_name == wire_name)
            .map(|(_, value)| value.as_str())
    }

    /// Every name the object may hold: its constants, then its fields.
    #[must_use]
    pub fn key_names(&self) -> Vec<&str> {
        self.constants
            .iter()
            .map(|(wire_name, _)| wire_name.as_str())
            .chain(self.fields.iter().map(|field| field.wire_name.as_str()))
            .collect()
    }
}

/// How a choice tells its alternatives apart.
pub enum Selection {
    /// A constant property every alternative has, with a different value in
    /// each, such as `method` or `state`.
    Discriminator(String),
    /// A required key only one alternative has, such as `result` or `error`
    /// in a response.
    PresentKey,
}

impl Selection {
    /// The discriminator's wire name, when the choice has one.
    #[must_use]
    pub fn discriminator(&self) -> Option<&str> {
        match self {
            Self::Discriminator(discriminator) => Some(discriminator),
            Self::PresentKey => None,
        }
    }
}

/// How one alternative of a choice is named and recognised.
pub struct ChoiceCase {
    /// The discriminator's value, or for a choice without one, the
    /// alternative's title: the wire form of the case's name.
    pub wire_case_name: String,
    /// The discriminator's value, or for a choice without one, the key only
    /// this alternative has.
    pub selector: String,
}

/// An object read with each field spelled for one language: `fields` holds
/// one spelling per field of `properties`, in the same order.
pub struct SpelledObject<'schema, Spelling> {
    pub properties: ObjectProperties<'schema>,
    pub fields: Vec<Spelling>,
}

impl<'schema, Spelling> SpelledObject<'schema, Spelling> {
    /// Reads the object at `node`, spelling each field with `spell`.
    ///
    /// # Errors
    ///
    /// When the object cannot be read, or `spell` refuses a field.
    pub fn read(
        node: &'schema Value,
        path: &str,
        spell: impl Fn(&PropertyField<'schema>) -> Result<Spelling, String>,
    ) -> Result<Self, String> {
        let properties = ObjectProperties::read(node, path)?;
        let fields = properties
            .fields
            .iter()
            .map(spell)
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Self { properties, fields })
    }
}

/// A choice as `read_choice` reads it.
pub struct ReadChoice<'schema, Spelling> {
    /// How the choice tells its alternatives apart.
    pub selection: Selection,
    /// Each alternative, in order, with its name, its selector and its
    /// spelled fields.
    pub cases: Vec<(ChoiceCase, SpelledObject<'schema, Spelling>)>,
}

/// The choice at `path`: how it tells its alternatives apart, and each
/// alternative, in order, with its name, its selector and its fields spelled
/// with `spell`.
///
/// # Errors
///
/// When an alternative cannot be read, or the alternatives cannot be told
/// apart.
pub fn read_choice<'schema, Spelling>(
    alternatives: &'schema [Value],
    path: &str,
    spell: impl Fn(&PropertyField<'schema>) -> Result<Spelling, String> + Copy,
) -> Result<ReadChoice<'schema, Spelling>, String> {
    let objects = alternatives
        .iter()
        .enumerate()
        .map(|(index, alternative)| {
            SpelledObject::read(alternative, &format!("{path}/oneOf/{index}"), spell)
        })
        .collect::<Result<Vec<_>, String>>()?;
    let properties: Vec<&ObjectProperties> =
        objects.iter().map(|object| &object.properties).collect();
    let (selection, cases) = choice_cases(alternatives, &properties, path)?;
    Ok(ReadChoice {
        selection,
        cases: cases.into_iter().zip(objects).collect(),
    })
}

/// The constant properties every alternative has with a distinct value in
/// each. Exactly one is the discriminator; a constant with the same value in
/// every alternative, such as `jsonrpc`, is a fixed field instead. With a
/// single alternative every constant qualifies, so the choice is refused
/// rather than guessed.
fn discriminator_of(shapes: &[&ObjectProperties], path: &str) -> Result<Option<String>, String> {
    let Some(first) = shapes.first() else {
        return Ok(None);
    };
    let candidates: Vec<&str> = first
        .constants
        .iter()
        .map(|(wire_name, _)| wire_name.as_str())
        .filter(|wire_name| {
            let values: Vec<Option<&str>> = shapes
                .iter()
                .map(|shape| shape.constant(wire_name))
                .collect();
            let distinct: BTreeSet<Option<&str>> = values.iter().copied().collect();
            values.iter().all(Option::is_some) && distinct.len() == shapes.len()
        })
        .collect();
    match candidates.as_slice() {
        [] => Ok(None),
        [only] => Ok(Some((*only).to_owned())),
        several => Err(format!(
            "{path}: cannot tell which constant discriminates the alternatives: {}",
            several.join(", ")
        )),
    }
}

/// A required field that no other alternative declares at all.
fn unique_required_key_of(shapes: &[&ObjectProperties], index: usize) -> Option<String> {
    let own = shapes.get(index)?;
    own.fields
        .iter()
        .filter(|field| field.required)
        .map(|field| field.wire_name.as_str())
        .find(|wire_name| {
            shapes.iter().enumerate().all(|(other_index, other)| {
                other_index == index || !other.key_names().contains(wire_name)
            })
        })
        .map(str::to_owned)
}

/// How the choice at `path`, whose alternatives read as `shapes`, tells them
/// apart, and each alternative's name and selector, in order; refused when
/// the alternatives cannot be told apart, or an alternative of a choice
/// without a discriminator has no title.
fn choice_cases(
    alternatives: &[Value],
    shapes: &[&ObjectProperties],
    path: &str,
) -> Result<(Selection, Vec<ChoiceCase>), String> {
    let selection =
        discriminator_of(shapes, path)?.map_or(Selection::PresentKey, Selection::Discriminator);
    let mut cases = Vec::new();
    for (index, (alternative, shape)) in alternatives.iter().zip(shapes).enumerate() {
        let case = match &selection {
            Selection::Discriminator(discriminator) => {
                let value = shape.constant(discriminator).unwrap_or_default().to_owned();
                ChoiceCase {
                    wire_case_name: value.clone(),
                    selector: value,
                }
            }
            Selection::PresentKey => {
                let title = alternative.get("title").and_then(Value::as_str).ok_or(format!(
                    "{path}/oneOf/{index}: an alternative of a choice without a discriminator needs a title to name it"
                ))?;
                let selector = unique_required_key_of(shapes, index).ok_or(format!(
                    "{path}: a choice without a discriminator needs, in each alternative, a required key no other alternative has"
                ))?;
                ChoiceCase {
                    wire_case_name: title.to_owned(),
                    selector,
                }
            }
        };
        cases.push(case);
    }
    Ok((selection, cases))
}

/// One part of the protocol version, checked against its definition's
/// bounds.
pub struct ProtocolVersionPart {
    /// `major` or `minor`.
    pub part: &'static str,
    /// The definition the part's property refers to.
    pub part_type: String,
    pub value: i64,
}

/// The protocol's fixed values, as `tfii-rust-codegen` writes them for Rust.
pub struct ProtocolConstants<'schema> {
    /// The major part, then the minor part.
    pub version_parts: Vec<ProtocolVersionPart>,
    /// The largest message in bytes.
    pub max_message_bytes: i64,
    /// Every request method, in the schema's order.
    pub request_methods: Vec<&'schema str>,
    /// Every notification method, in the schema's order.
    pub notification_methods: Vec<&'schema str>,
}

impl ProtocolConstants<'_> {
    /// Each version part spelled by `spell`, joined by commas, as the
    /// arguments that build the protocol version.
    pub fn version_arguments(&self, spell: impl Fn(&ProtocolVersionPart) -> String) -> String {
        let spelled: Vec<String> = self.version_parts.iter().map(spell).collect();
        spelled.join(", ")
    }
}

/// The protocol's fixed values.
///
/// # Errors
///
/// When a version part is missing, refers to no definition or is outside
/// that definition's bounds, when `ProtocolVersion` does not require major
/// then minor, when the message limit is missing, or when a request or
/// notification alternative has no constant method.
pub fn protocol_constants<'schema>(
    schema: &Value,
    definitions: &'schema Map<String, Value>,
) -> Result<ProtocolConstants<'schema>, String> {
    let required_order: Vec<&str> = definitions
        .get("ProtocolVersion")
        .and_then(|definition| definition.get("required"))
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |names| {
            names.iter().filter_map(Value::as_str).collect()
        });
    if required_order != ["major", "minor"] {
        return Err("ProtocolVersion must require major, then minor".to_owned());
    }
    Ok(ProtocolConstants {
        version_parts: protocol_version_parts(schema, definitions)?,
        max_message_bytes: schema
            .get(MAX_MESSAGE_BYTES_KEY)
            .and_then(Value::as_i64)
            .ok_or("no message limit")?,
        request_methods: method_names(definitions, "Request")?,
        notification_methods: method_names(definitions, "Notification")?,
    })
}

/// The protocol version's major and minor parts, in that order.
fn protocol_version_parts(
    schema: &Value,
    definitions: &Map<String, Value>,
) -> Result<Vec<ProtocolVersionPart>, String> {
    let mut parts = Vec::new();
    for part in ["major", "minor"] {
        let value = schema
            .pointer(&format!("/{PROTOCOL_VERSION_KEY}/{part}"))
            .and_then(Value::as_i64)
            .ok_or(format!("no {part} version"))?;
        let part_type = definitions
            .get("ProtocolVersion")
            .and_then(|definition| definition.pointer(&format!("/properties/{part}/$ref")))
            .and_then(Value::as_str)
            .and_then(definition_name)
            .ok_or(format!(
                "ProtocolVersion needs a {part} that refers to a definition"
            ))?;
        let part_definition = &definitions[part_type];
        let within = |key: &str, accepts: fn(i64, i64) -> bool| {
            part_definition
                .get(key)
                .and_then(Value::as_i64)
                .is_some_and(|limit| accepts(value, limit))
        };
        if !(within("minimum", |found, limit| found >= limit)
            && within("maximum", |found, limit| found <= limit))
        {
            return Err(format!(
                "the {part} protocol version {value} is outside the bounds of {part_type}"
            ));
        }
        parts.push(ProtocolVersionPart {
            part,
            part_type: part_type.to_owned(),
            value,
        });
    }
    Ok(parts)
}

/// The constant `method` of every alternative of `definition_name`, such as
/// `Request` or `Notification`, in the schema's order.
fn method_names<'schema>(
    definitions: &'schema Map<String, Value>,
    definition_name: &str,
) -> Result<Vec<&'schema str>, String> {
    definitions
        .get(definition_name)
        .and_then(|definition| definition.get("oneOf"))
        .and_then(Value::as_array)
        .ok_or(format!("{definition_name} is not a oneOf"))?
        .iter()
        .map(|alternative| {
            alternative
                .pointer("/properties/method/const")
                .and_then(Value::as_str)
                .ok_or(format!(
                    "a {definition_name} alternative has no constant method"
                ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        ObjectProperties, ReadChoice, Selection, grouped_integer_literal, lower_camel_name,
        protocol_constants, quoted_literal, read_choice, upper_camel_name, wrapped_lines,
    };
    use crate::generator_testing::small_schema;

    #[test]
    fn wire_names_split_into_words() {
        assert_eq!(upper_camel_name("display_name"), "DisplayName");
        assert_eq!(upper_camel_name("things.list"), "ThingsList");
        assert_eq!(lower_camel_name("not-focusable"), "notFocusable");
    }

    #[test]
    fn literals_are_escaped_and_grouped() {
        assert_eq!(quoted_literal(r#"a"b\c"#), r#""a\"b\\c""#);
        assert_eq!(grouped_integer_literal(-1_000_000), "-1_000_000");
        assert_eq!(grouped_integer_literal(5), "5");
    }

    #[test]
    fn text_wraps_at_word_boundaries() {
        let lines = wrapped_lines(&"word ".repeat(40), 30);
        assert!(lines.len() > 3);
        assert!(lines.iter().all(|line| line.len() <= 30));
    }

    #[test]
    fn required_fields_come_first_then_optional_ones_by_name() {
        let node = json!({
            "required": ["zeta", "kind"],
            "properties": {"alpha": {}, "zeta": {}, "kind": {"const": "k"}, "beta": {}},
        });
        let read = ObjectProperties::read(&node, "here").expect("reads");
        let names: Vec<&str> = read
            .fields
            .iter()
            .map(|field| field.wire_name.as_str())
            .collect();
        assert_eq!(names, ["zeta", "alpha", "beta"]);
        assert_eq!(read.constant("kind"), Some("k"));
    }

    #[test]
    fn a_choice_without_a_discriminator_selects_by_a_unique_required_key() {
        let alternatives = [
            json!({"title": "Success", "required": ["result"], "properties": {"result": {}}}),
            json!({"title": "Failure", "required": ["error"], "properties": {"error": {}}}),
        ];
        let ReadChoice { selection, cases } =
            read_choice(&alternatives, "here", |field| Ok(field.wire_name.clone()))
                .expect("selects");
        assert!(matches!(selection, Selection::PresentKey));
        assert_eq!(cases[0].0.wire_case_name, "Success");
        assert_eq!(cases[1].0.selector, "error");
        assert_eq!(cases[1].1.fields, ["error"]);
    }

    /// Both generators build the protocol version from its parts in the
    /// order they are listed, so a `ProtocolVersion` must require major,
    /// then minor, and nothing else.
    #[test]
    fn a_protocol_version_not_requiring_major_then_minor_is_refused() {
        let schema = small_schema();
        let definitions = schema["$defs"].as_object().expect("definitions");
        let constants = protocol_constants(&schema, definitions).expect("the small schema reads");
        let parts: Vec<(&str, i64)> = constants
            .version_parts
            .iter()
            .map(|version_part| (version_part.part, version_part.value))
            .collect();
        assert_eq!(parts, [("major", 2), ("minor", 7)]);

        for required in [
            json!(["minor", "major"]),
            json!(["major"]),
            json!(["major", "minor", "patch"]),
        ] {
            let mut changed = small_schema();
            changed["$defs"]["ProtocolVersion"]["required"] = required.clone();
            let definitions = changed["$defs"].as_object().expect("definitions");
            let refusal = protocol_constants(&changed, definitions)
                .err()
                .expect("refused");
            assert_eq!(
                refusal, "ProtocolVersion must require major, then minor",
                "{required}"
            );
        }
    }
}
