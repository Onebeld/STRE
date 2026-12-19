pub trait StrOrEmpty<'a> {
    fn or_empty(self, fallback: &'a str) -> &'a str;
}

impl<'a> StrOrEmpty<'a> for &'a str {
    fn or_empty(self, fallback: &'a str) -> &'a str {
        if self.trim().is_empty() { fallback } else { self }
    }
}