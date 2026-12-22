pub(super) struct Cursor<'a> {
    rest: &'a str,
}

impl<'a> Cursor<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self { rest: text }
    }

    pub(super) fn skip_separators(&mut self) {
        let trimmed = self.rest.trim_start();
        self.rest = match trimmed.strip_prefix(',') {
            Some(after) => after.trim_start(),
            None => trimmed,
        };
    }

    pub(super) fn is_at_end(&mut self) -> bool {
        self.skip_separators();
        self.rest.is_empty()
    }

    pub(super) fn starts_number(&mut self) -> bool {
        self.skip_separators();
        number_length(self.rest).is_some()
    }

    pub(super) fn letter(&mut self) -> Option<char> {
        self.skip_separators();
        let first = self.rest.chars().next()?;
        if first.is_ascii_alphabetic() {
            self.rest = self.rest.get(first.len_utf8()..)?;
            Some(first)
        } else {
            None
        }
    }

    pub(super) fn number(&mut self) -> Option<f32> {
        self.skip_separators();
        let length = number_length(self.rest)?;
        let value: f32 = self.rest.get(..length)?.parse().ok()?;
        self.rest = self.rest.get(length..)?;
        value.is_finite().then_some(value)
    }

    pub(super) fn eat(&mut self, wanted: char) -> bool {
        self.skip_separators();
        match self.rest.strip_prefix(wanted) {
            Some(after) => {
                self.rest = after;
                true
            }
            None => false,
        }
    }

    pub(super) fn until(&mut self, stop: char) -> Option<&'a str> {
        let end = self.rest.find(stop)?;
        let taken = self.rest.get(..end)?;
        self.rest = self.rest.get(end + stop.len_utf8()..)?;
        Some(taken)
    }

    pub(super) fn name(&mut self) -> &'a str {
        self.skip_separators();
        let end = self
            .rest
            .find(|character: char| !character.is_ascii_alphabetic())
            .unwrap_or(self.rest.len());
        let (name, after) = self.rest.split_at(end);
        self.rest = after;
        name
    }
}

fn number_length(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut index = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        index += 1;
    }
    let integer_start = index;
    while bytes.get(index).is_some_and(u8::is_ascii_digit) {
        index += 1;
    }
    let mut digits = index - integer_start;
    if bytes.get(index) == Some(&b'.') {
        let fraction_start = index + 1;
        let mut end = fraction_start;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        digits += end - fraction_start;
        index = end;
    }
    if digits == 0 {
        return None;
    }
    if matches!(bytes.get(index), Some(b'e' | b'E')) {
        let mut end = index + 1;
        if matches!(bytes.get(end), Some(b'+' | b'-')) {
            end += 1;
        }
        let exponent_start = end;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        if end > exponent_start {
            index = end;
        }
    }
    Some(index)
}
