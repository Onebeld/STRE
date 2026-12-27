pub trait FormatWithSpaces {
    fn to_spaced_string(&self) -> String;
}

fn format_unsigned_str(s: &str, is_negative: bool) -> String {
    let bytes = s.as_bytes();
    let spaces = (bytes.len() - 1) / 3;
    let sign_len = usize::from(is_negative);
    let mut out = String::with_capacity(bytes.len() + spaces + sign_len);

    if is_negative {
        out.push('-');
    }

    for (i, chunk) in bytes.rchunks(3).rev().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(std::str::from_utf8(chunk).unwrap());
    }

    out
}

macro_rules! impl_format_unsigned {
    ($($t:ty),*) => {
        $(
            impl FormatWithSpaces for $t {
                fn to_spaced_string(&self) -> String {
                    format_unsigned_str(&self.to_string(), false)
                }
            }
        )*
    };
}

macro_rules! impl_format_signed {
    ($($t:ty),*) => {
        $(
            impl FormatWithSpaces for $t {
                fn to_spaced_string(&self) -> String {
                    format_unsigned_str(&self.unsigned_abs().to_string(), *self < 0)
                }
            }
        )*
    };
}

impl_format_unsigned!(u8, u16, u32, u64, u128, usize);
impl_format_signed!(i8, i16, i32, i64, i128, isize);