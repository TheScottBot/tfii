//! The renderer's theme bounds are the theme format's (datum 0.7): its table
//! equals the schema's, every built in theme passes, and a token outside its
//! bound or not a number is refused, naming the token.

use tfii_drawn_panel::{DrawnPanelError, NUMERIC_TOKEN_BOUNDS, PanelTheme};

use crate::support::{built_in_themes, repository_file, thyme_theme};
use crate::totality::set_numeric_token;

/// Each numeric token's bounds as `shared/theme/tfii-theme.schema.json`
/// states them, directly, in a `oneOf` beside `system`, or through a `$ref`.
fn schema_bounds() -> Vec<(String, f64, f64)> {
    let schema_path = repository_file("shared/theme/tfii-theme.schema.json");
    let schema_text = std::fs::read_to_string(&schema_path)
        .unwrap_or_else(|read_error| panic!("reading {}: {read_error}", schema_path.display()));
    let schema: serde_json::Value =
        serde_json::from_str(&schema_text).expect("the theme schema is JSON");
    let definitions = &schema["$defs"];
    let resolve = |property: &serde_json::Value| -> serde_json::Value {
        match property["$ref"].as_str() {
            Some(reference) => {
                let name = reference.trim_start_matches("#/$defs/");
                definitions[name].clone()
            }
            None => property.clone(),
        }
    };
    let mut bounds = Vec::new();
    let properties = schema["properties"]["tokens"]["properties"]
        .as_object()
        .expect("the schema lists the tokens");
    for (token, property) in properties {
        let property = resolve(property);
        let alternatives = property["oneOf"]
            .as_array()
            .cloned()
            .unwrap_or_else(|| vec![property.clone()]);
        for alternative in alternatives {
            if let (Some(minimum), Some(maximum)) = (
                alternative["minimum"].as_f64(),
                alternative["maximum"].as_f64(),
            ) {
                bounds.push((token.clone(), minimum, maximum));
            }
        }
    }
    bounds.sort_by(|first, second| first.0.cmp(&second.0));
    bounds
}

#[test]
fn the_renderer_bounds_every_numeric_token_exactly_as_the_schema_does() {
    let mut renderer_bounds: Vec<(String, f64, f64)> = NUMERIC_TOKEN_BOUNDS
        .iter()
        .map(|token_bound| {
            (
                token_bound.token.to_owned(),
                token_bound.minimum,
                token_bound.maximum,
            )
        })
        .collect();
    renderer_bounds.sort_by(|first, second| first.0.cmp(&second.0));
    assert_eq!(renderer_bounds, schema_bounds());
}

#[test]
fn every_built_in_theme_passes_the_check() {
    for (theme_name, theme) in built_in_themes() {
        assert_eq!(theme.check(), Ok(()), "{theme_name}");
    }
}

fn with_token(token: &str, value: f64) -> PanelTheme {
    let mut theme = thyme_theme();
    set_numeric_token(&mut theme, token, value);
    theme
}

#[test]
fn a_token_outside_its_bound_or_not_a_number_is_refused_naming_it() {
    for token_bound in NUMERIC_TOKEN_BOUNDS {
        let token = token_bound.token;
        let whole = matches!(token, "glow_passes" | "visible_rows");
        let step = if whole { 1.0 } else { 0.001 };
        let mut outside = vec![token_bound.minimum - step, token_bound.maximum + step];
        if !whole {
            outside.extend([f64::NAN, f64::INFINITY]);
        }
        for value in outside {
            if value < 0.0 && whole {
                continue;
            }
            assert_eq!(
                with_token(token, value).check(),
                Err(DrawnPanelError::ThemeTokenOutOfRange { token }),
                "{token} at {value}"
            );
        }
        for value in [token_bound.minimum, token_bound.maximum] {
            assert_eq!(
                with_token(token, value).check(),
                Ok(()),
                "{token} at {value}"
            );
        }
    }
}
