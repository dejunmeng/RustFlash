#[derive(Clone, Copy)]
enum TextRestrictToken {
    Char(char),
    Caret,
    Range,
}

/// Flash TextField.restrict interval-list filtering.
pub struct TextRestrict {
    allowed: Vec<(char, char)>,
    disallowed: Vec<(char, char)>,
}

impl TextRestrict {
    const ALL: (char, char) = ('\0', char::MAX);

    pub fn allow_all() -> Self {
        Self { allowed: vec![Self::ALL], disallowed: Vec::new() }
    }

    pub fn from_pattern(pattern: Option<&str>) -> Self {
        let Some(pattern) = pattern else { return Self::allow_all() };
        if pattern.is_empty() {
            return Self { allowed: Vec::new(), disallowed: Vec::new() };
        }
        let tokens = Self::tokenize(pattern);
        let (allowed, disallowed) = Self::parse(&tokens);
        Self { allowed, disallowed }
    }

    fn tokenize(pattern: &str) -> Vec<TextRestrictToken> {
        let mut tokens = Vec::new();
        let mut chars = pattern.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    if let Some(escaped) = chars.next() {
                        tokens.push(TextRestrictToken::Char(escaped));
                    }
                }
                '^' => tokens.push(TextRestrictToken::Caret),
                '-' => tokens.push(TextRestrictToken::Range),
                c => tokens.push(TextRestrictToken::Char(c)),
            }
        }
        tokens
    }

    fn parse(tokens: &[TextRestrictToken]) -> (Vec<(char, char)>, Vec<(char, char)>) {
        let mut allowed = Vec::new();
        let mut disallowed = Vec::new();
        let mut current = Vec::new();
        let mut last_char = None;
        let mut now_allowing = true;
        let mut index = 0;
        while index < tokens.len() {
            match tokens[index] {
                TextRestrictToken::Char(c) => {
                    current.push((c, c));
                    last_char = Some(c);
                    index += 1;
                }
                TextRestrictToken::Caret => {
                    if now_allowing {
                        if current.is_empty() && allowed.is_empty() {
                            allowed.push(Self::ALL);
                        } else {
                            allowed.append(&mut current);
                        }
                    } else {
                        disallowed.append(&mut current);
                    }
                    now_allowing = !now_allowing;
                    last_char = None;
                    index += 1;
                }
                TextRestrictToken::Range => {
                    let start = match last_char {
                        Some(c) => {
                            current.pop();
                            c
                        }
                        None => '\0',
                    };
                    let end = match tokens.get(index + 1) {
                        Some(TextRestrictToken::Char(c)) => {
                            index += 1;
                            *c
                        }
                        _ => start,
                    };
                    current.push((start, end.max(start)));
                    last_char = None;
                    index += 1;
                }
            }
        }
        if now_allowing {
            allowed.append(&mut current);
        } else {
            disallowed.append(&mut current);
        }
        (allowed, disallowed)
    }

    fn contains(character: char, intervals: &[(char, char)]) -> bool {
        intervals.iter().any(|&(lo, hi)| character >= lo && character <= hi)
    }

    fn is_allowed(&self, character: char) -> bool {
        Self::contains(character, &self.allowed)
            && !Self::contains(character, &self.disallowed)
    }

    fn to_allowed(&self, character: char) -> Option<char> {
        if self.is_allowed(character) {
            Some(character)
        } else if self.is_allowed(character.to_ascii_uppercase()) {
            Some(character.to_ascii_uppercase())
        } else if self.is_allowed(character.to_ascii_lowercase()) {
            Some(character.to_ascii_lowercase())
        } else {
            None
        }
    }

    pub fn filter(&self, text: &str) -> String {
        text.chars().filter_map(|c| self.to_allowed(c)).collect()
    }
}
