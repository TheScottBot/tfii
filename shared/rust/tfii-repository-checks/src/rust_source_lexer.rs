//! Blanks out Rust comments and string and character literals, keeping line
//! breaks, so token checks see only code. A word inside a comment or a string
//! is prose or data, not a use of the keyword it spells.

/// What a character of Rust source is part of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Region {
    Code,
    Comment,
    Literal,
}

/// Keeps code, blanks comments and literals.
#[must_use]
pub fn mask_comments_and_literals(source: &str) -> String {
    keep_only(source, Region::Code)
}

/// Keeps comment text, blanks code and literals, so prose rules see only the
/// prose a comment holds.
#[must_use]
pub fn comment_text(source: &str) -> String {
    keep_only(source, Region::Comment)
}

fn keep_only(source: &str, kept_region: Region) -> String {
    classify(source)
        .into_iter()
        .map(|(character, region)| {
            if region == kept_region || character == '\n' {
                character
            } else {
                ' '
            }
        })
        .collect()
}

fn classify(source: &str) -> Vec<(char, Region)> {
    let characters: Vec<char> = source.chars().collect();
    let mut classified = Vec::with_capacity(characters.len());
    let mut position = 0;
    while position < characters.len() {
        let current = characters[position];
        let following = characters.get(position + 1).copied();
        if current == '/' && following == Some('/') {
            while position < characters.len() && characters[position] != '\n' {
                classified.push((characters[position], Region::Comment));
                position += 1;
            }
        } else if current == '/' && following == Some('*') {
            position = classify_block_comment(&characters, position, &mut classified);
        } else if let Some(hash_count) = raw_string_hashes(&characters, position) {
            position = classify_raw_string(&characters, position, hash_count, &mut classified);
        } else if current == '"' {
            position = classify_quoted(&characters, position, '"', &mut classified);
        } else if current == '\'' && is_character_literal(&characters, position) {
            position = classify_quoted(&characters, position, '\'', &mut classified);
        } else {
            classified.push((current, Region::Code));
            position += 1;
        }
    }
    classified
}

/// Rust block comments nest, so depth is counted rather than stopping at the
/// first closing marker.
fn classify_block_comment(
    characters: &[char],
    start: usize,
    classified: &mut Vec<(char, Region)>,
) -> usize {
    let mut depth = 0usize;
    let mut position = start;
    while position < characters.len() {
        let pair = (characters[position], characters.get(position + 1).copied());
        let step = match pair {
            ('/', Some('*')) => {
                depth += 1;
                2
            }
            ('*', Some('/')) => {
                depth -= 1;
                2
            }
            _ => 1,
        };
        for &character in &characters[position..position + step] {
            classified.push((character, Region::Comment));
        }
        position += step;
        if step == 2 && depth == 0 {
            return position;
        }
    }
    position
}

fn is_identifier_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// Recognises `r"`, `r#"`, `br"` and the like at a token start, returning the
/// number of hashes.
fn raw_string_hashes(characters: &[char], position: usize) -> Option<usize> {
    if characters[position] != 'r' {
        return None;
    }
    let before = position.checked_sub(1).map(|index| characters[index]);
    let starts_token = match before {
        None => true,
        Some('b') => position < 2 || !is_identifier_character(characters[position - 2]),
        Some(previous) => !is_identifier_character(previous),
    };
    if !starts_token {
        return None;
    }
    let mut hash_count = 0;
    while characters.get(position + 1 + hash_count) == Some(&'#') {
        hash_count += 1;
    }
    (characters.get(position + 1 + hash_count) == Some(&'"')).then_some(hash_count)
}

fn classify_raw_string(
    characters: &[char],
    start: usize,
    hash_count: usize,
    classified: &mut Vec<(char, Region)>,
) -> usize {
    let mut position = start;
    let body_start = start + 2 + hash_count;
    while position < characters.len() {
        let closes = position >= body_start
            && characters[position] == '"'
            && (1..=hash_count).all(|offset| characters.get(position + offset) == Some(&'#'));
        if closes {
            for &character in &characters[position..=position + hash_count] {
                classified.push((character, Region::Literal));
            }
            return position + 1 + hash_count;
        }
        classified.push((characters[position], Region::Literal));
        position += 1;
    }
    position
}

/// A quoted literal, honouring backslash escapes, including both quotes.
fn classify_quoted(
    characters: &[char],
    start: usize,
    quote: char,
    classified: &mut Vec<(char, Region)>,
) -> usize {
    classified.push((characters[start], Region::Literal));
    let mut position = start + 1;
    while position < characters.len() {
        let current = characters[position];
        classified.push((current, Region::Literal));
        position += 1;
        if current == '\\' {
            if let Some(&escaped) = characters.get(position) {
                classified.push((escaped, Region::Literal));
                position += 1;
            }
        } else if current == quote {
            return position;
        }
    }
    position
}

/// A quote starts a character literal when it is followed by an escape, or by
/// one character and a closing quote; otherwise it begins a lifetime.
fn is_character_literal(characters: &[char], position: usize) -> bool {
    match characters.get(position + 1) {
        Some('\\') => true,
        Some(_) => characters.get(position + 2) == Some(&'\''),
        None => false,
    }
}

/// Splits a line of masked code into its identifier words, each with its
/// starting byte offset, so a keyword is never found inside a longer name.
#[must_use]
pub fn identifier_words(line: &str) -> Vec<(usize, &str)> {
    let mut words = Vec::new();
    let mut word_start = None;
    for (offset, character) in line.char_indices() {
        match (word_start, is_identifier_character(character)) {
            (None, true) => word_start = Some(offset),
            (Some(start), false) => {
                words.push((start, &line[start..offset]));
                word_start = None;
            }
            _ => {}
        }
    }
    if let Some(start) = word_start {
        words.push((start, &line[start..]));
    }
    words
}

#[cfg(test)]
mod tests {
    use super::{comment_text, mask_comments_and_literals};

    #[test]
    fn comment_text_keeps_comments_and_drops_strings_that_look_like_comments() {
        let text = comment_text("let link = \"// not a comment\"; // real comment\n");
        assert!(text.contains("real comment"));
        assert!(!text.contains("not a comment"));
    }

    #[test]
    fn line_comments_are_blanked_and_line_breaks_kept() {
        let code = "let kept = 1;";
        let comment = " // unsafe words here";
        let masked = mask_comments_and_literals(&format!("{code}{comment}\nnext"));
        assert_eq!(masked, format!("{code}{}\nnext", " ".repeat(comment.len())));
    }

    #[test]
    fn nested_block_comments_are_blanked() {
        let masked = mask_comments_and_literals("a /* one /* two */ still */ b");
        assert_eq!(masked.trim_end(), "a                           b");
    }

    #[test]
    fn string_contents_are_blanked_including_escaped_quotes() {
        let masked = mask_comments_and_literals(r#"call("unsafe \" text") + 1"#);
        assert!(!masked.contains("unsafe"));
        assert!(masked.ends_with(") + 1"));
    }

    #[test]
    fn raw_strings_are_blanked() {
        let masked = mask_comments_and_literals("x(r#\"unsafe \"quoted\" \"#) + 2");
        assert!(!masked.contains("unsafe"));
        assert!(masked.ends_with(") + 2"));
    }

    #[test]
    fn lifetimes_survive_and_character_literals_are_blanked() {
        let masked = mask_comments_and_literals("fn name<'life>(value: &'life str) { 'u' }");
        assert!(masked.contains("<'life>"));
        assert!(!masked.contains("'u'"));
    }
}
